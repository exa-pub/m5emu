//! An SDHC card, from the SD Physical Layer Simplified Specification: the command set a FAT
//! driver uses (identification, single- and multi-block read and write, erase, status, SCR /
//! CSD / CID, the high-speed switch), in both of the card's bus modes.
//!
//! - **SPI mode**, entered by CMD0 with CS low: exchanged one byte at a time, full duplex —
//!   `peek()` is what it shifts out during the next byte, `xfer()` completes that byte with what
//!   the host sent; data carries a correct CRC16 because hosts check it.
//! - **SD mode** (the mode a card powers up in), for an SD host on CMD and DAT0..3: commands
//!   and their responses whole (`sd_command`), the data phase as blocks (`sd_read_data`,
//!   `sd_write_data`); the card's state machine (idle, ready, ident, stby, tran, data, rcv) and
//!   its relative address decide what it answers (Simplified Specification 4.3, 4.8). CRCs on
//!   the lines are left to the host model. The card leaves SPI mode only by losing power.
//!
//! The contents live in memory or in an image file on the host. `fat16_image` builds a
//! partitioned, FAT16-formatted card so firmware that mounts a filesystem finds one.
use std::collections::VecDeque;
use std::io::{Read, Seek, SeekFrom, Write};

pub const BLOCK: usize = 512;

pub enum Backing {
    Memory(Vec<u8>),
    File { file: std::fs::File, blocks: u32, read_only: bool },
}
/// A card in memory is saved with the machine; an image file on the host is written in place
/// and is not (docs/snapshots.md).
impl emu_snap::Snap for Backing {
    fn snap(&mut self, s: &mut emu_snap::Snapper) {
        match self {
            Backing::Memory(v) => { let mut memory = true; emu_snap::Snap::snap(&mut memory, s); if !memory { s.fail("the snapshot's card was an image file"); } v.snap(s) }
            Backing::File { .. } => s.fail("an SD card image file (--sd FILE) is written in place and cannot be saved in a snapshot"),
        }
    }
}
impl Backing {
    pub fn blocks(&self) -> u32 { match self { Backing::Memory(v) => (v.len() / BLOCK) as u32, Backing::File { blocks, .. } => *blocks } }
    fn read(&mut self, block: u32, out: &mut [u8; BLOCK]) -> bool {
        if block >= self.blocks() { return false; }
        match self {
            Backing::Memory(v) => { let o = block as usize * BLOCK; out.copy_from_slice(&v[o..o + BLOCK]); true }
            Backing::File { file, .. } => file.seek(SeekFrom::Start(block as u64 * BLOCK as u64)).is_ok() && file.read_exact(out).is_ok(),
        }
    }
    fn write(&mut self, block: u32, data: &[u8]) -> bool {
        if block >= self.blocks() { return false; }
        match self {
            Backing::Memory(v) => { let o = block as usize * BLOCK; v[o..o + BLOCK].copy_from_slice(data); true }
            Backing::File { read_only: true, .. } => false,
            Backing::File { file, .. } => file.seek(SeekFrom::Start(block as u64 * BLOCK as u64)).is_ok() && file.write_all(data).is_ok(),
        }
    }
}

#[derive(emu_snap::Snap)]
enum Rx { Command, WriteToken { block: u32, multi: bool }, WriteData { block: u32, multi: bool } }

/// The state of a card in SD mode (`CURRENT_STATE` of the card status, specification 4.10.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, emu_snap::Snap)]
pub enum SdState { Idle = 0, Ready = 1, Ident = 2, Stby = 3, Tran = 4, Data = 5, Rcv = 6, Prg = 7, Dis = 8 }

/// What the data lines carry after the last SD-mode command.
#[derive(Clone, Debug, PartialEq, Eq, emu_snap::Snap)]
enum SdData { None, Read { block: u32, multi: bool }, Write { block: u32, multi: bool }, Bytes(Vec<u8>) }

#[derive(emu_snap::Snap)]
pub struct SdCard {
    pub backing: Backing,
    rx: Rx,
    cmd: [u8; 6], cmd_n: usize,
    out: VecDeque<u8>,
    data: Vec<u8>,
    /// in idle state: after CMD0, until ACMD41 completes
    idle: bool,
    /// CMD55 was the previous command: the next one is an application command
    app: bool,
    init_polls: u8,
    read_multi: Option<u32>,
    serial: u32,
    pub blocks_read: u64,
    pub blocks_written: u64,
    pub commands: u64,
    /// the contents changed since the host last looked (`take_dirty`)
    dirty: bool,
    pub log: bool,
    /// CMD0 came with CS low: the card speaks SPI until it loses power
    spi: bool,
    sd_state: SdState,
    rca: u16,
    /// ACMD6 switched the data bus to four lines
    wide: bool,
    /// CMD6 selected high speed (function 1 of group 1)
    high_speed: bool,
    sd_data: SdData,
    /// CMD32 / CMD33: the first and last block an erase (CMD38) clears
    erase: (u32, u32),
}

pub fn crc7(data: &[u8]) -> u8 {
    let mut crc = 0u8;
    for &byte in data {
        let mut d = byte;
        for _ in 0..8 { crc <<= 1; if (d ^ crc) & 0x80 != 0 { crc ^= 0x09; } d <<= 1; }
    }
    crc & 0x7f
}
pub fn crc16(data: &[u8]) -> u16 {
    let mut crc = 0u16;
    for &byte in data {
        crc ^= (byte as u16) << 8;
        for _ in 0..8 { crc = if crc & 0x8000 != 0 { (crc << 1) ^ 0x1021 } else { crc << 1 }; }
    }
    crc
}

impl SdCard {
    pub fn new(backing: Backing) -> Self {
        SdCard { backing, rx: Rx::Command, cmd: [0; 6], cmd_n: 0, out: VecDeque::new(), data: Vec::with_capacity(BLOCK + 2), idle: true, app: false, init_polls: 0,
                 read_multi: None, serial: 0x4d35_c0de, blocks_read: 0, blocks_written: 0, commands: 0, dirty: false, log: false,
                 spi: false, sd_state: SdState::Idle, rca: 0, wide: false, high_speed: false, sd_data: SdData::None, erase: (0, 0) }
    }
    /// A card of `megabytes` held in memory, partitioned and formatted FAT16.
    pub fn formatted(megabytes: u32) -> Self { Self::new(Backing::Memory(fat16_image(megabytes.clamp(8, 2000) as usize * 1024 * 1024, "M5EMU SD"))) }
    /// A card backed by an image file; its size is rounded down to whole blocks.
    pub fn from_file(path: &str, read_only: bool) -> std::io::Result<Self> {
        let file = std::fs::OpenOptions::new().read(true).write(!read_only).open(path)?;
        let blocks = (file.metadata()?.len() / BLOCK as u64).min(u32::MAX as u64) as u32;
        if blocks == 0 { return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "card image is smaller than one block")); }
        Ok(Self::new(Backing::File { file, blocks, read_only }))
    }
    pub fn take_dirty(&mut self) -> bool { std::mem::take(&mut self.dirty) }
    pub fn size_bytes(&self) -> u64 { self.backing.blocks() as u64 * BLOCK as u64 }

    /// The card lost power or was re-inserted: back to the state before CMD0.
    pub fn power_cycle(&mut self) {
        self.rx = Rx::Command; self.cmd_n = 0; self.out.clear(); self.data.clear(); self.idle = true; self.app = false; self.init_polls = 0; self.read_multi = None;
        self.spi = false; self.sd_reset();
    }
    /// Whether the card speaks SPI (it got CMD0 with CS low since it was powered).
    pub fn spi_mode(&self) -> bool { self.spi }
    /// The data bus width ACMD6 set in SD mode: 1 or 4.
    pub fn bus_width(&self) -> u8 { if self.wide { 4 } else { 1 } }
    pub fn sd_state(&self) -> SdState { self.sd_state }
    /// CS went high. A command in flight is dropped; an open multi-block transfer is not.
    pub fn deselect(&mut self) { self.cmd_n = 0; }

    /// The byte the card puts on MISO during the next exchange.
    pub fn peek(&mut self) -> u8 { self.refill(); self.out.front().copied().unwrap_or(0xff) }
    /// One byte exchanged with the host.
    pub fn xfer(&mut self, mosi: u8) -> u8 {
        self.refill();
        let out = self.out.pop_front().unwrap_or(0xff);
        self.input(mosi);
        out
    }

    fn refill(&mut self) {
        if !self.out.is_empty() { return; }
        if let Some(block) = self.read_multi {
            self.queue_block(block);
            self.read_multi = if block.checked_add(1).is_some_and(|next| next < self.backing.blocks()) { Some(block + 1) } else { None };
        }
    }
    fn queue_data(&mut self, data: &[u8]) {
        self.out.push_back(0xff);
        self.out.push_back(0xfe);
        self.out.extend(data.iter().copied());
        let crc = crc16(data);
        self.out.push_back((crc >> 8) as u8); self.out.push_back(crc as u8);
    }
    fn queue_block(&mut self, block: u32) {
        let mut buf = [0u8; BLOCK];
        if self.backing.read(block, &mut buf) { self.blocks_read += 1; self.queue_data(&buf); }
        else { self.out.push_back(0xff); self.out.push_back(0x09); }          // data error token: out of range
    }

    fn input(&mut self, b: u8) {
        match self.rx {
            Rx::Command => self.command_byte(b),
            Rx::WriteToken { block, multi } => match b {
                0xfe if !multi => { self.data.clear(); self.rx = Rx::WriteData { block, multi }; }
                0xfc if multi => { self.data.clear(); self.rx = Rx::WriteData { block, multi }; }
                0xfd if multi => { self.rx = Rx::Command; self.out.clear(); self.out.extend([0xff, 0x00]); }     // stop tran: one byte, busy, ready
                // anything shaped like a command ends the write (CMD12 / CMD13 from a driver giving up)
                _ if b & 0xc0 == 0x40 => { self.rx = Rx::Command; self.cmd_n = 0; self.command_byte(b); }
                _ => {}
            },
            Rx::WriteData { block, multi } => {
                self.data.push(b);
                if self.data.len() == BLOCK + 2 {
                    let data = std::mem::take(&mut self.data);
                    let ok = self.backing.write(block, &data[..BLOCK]);
                    if ok { self.blocks_written += 1; self.dirty = true; }
                    self.out.clear();
                    // data response: accepted / write error, then one byte of busy
                    self.out.extend([if ok { 0x05 } else { 0x0d }, 0x00]);
                    self.rx = if multi { Rx::WriteToken { block: block.wrapping_add(1), multi } } else { Rx::Command };
                    self.data = data; self.data.clear();
                }
            }
        }
    }

    fn command_byte(&mut self, b: u8) {
        if self.cmd_n == 0 && b & 0xc0 != 0x40 { return; }             // start bit 0, transmission bit 1
        self.cmd[self.cmd_n] = b; self.cmd_n += 1;
        if self.cmd_n == 6 { self.cmd_n = 0; self.execute(); }
    }

    fn execute(&mut self) {
        let index = self.cmd[0] & 0x3f;
        let arg = u32::from_be_bytes([self.cmd[1], self.cmd[2], self.cmd[3], self.cmd[4]]);
        let app = std::mem::take(&mut self.app);
        self.commands += 1;
        self.read_multi = None;
        self.out.clear();
        self.out.push_back(0xff);                                      // N_CR: one byte before the response
        let r1 = self.idle as u8;
        if self.log { eprintln!("[sd] {}CMD{} arg {:#010x}", if app { "A" } else { "" }, index, arg); }
        let blocks = self.backing.blocks();
        match (app, index) {
            (_, 0) => { self.idle = true; self.init_polls = 0; self.rx = Rx::Command; self.spi = true; self.sd_reset(); self.out.push_back(0x01); }
            (_, 8) => { self.out.extend([r1, 0x00, 0x00, (arg >> 8) as u8 & 0x0f, arg as u8]); }
            (_, 55) => { self.app = true; self.out.push_back(r1); }
            (true, 41) | (false, 1) => {
                // initialisation takes a poll or two, as it does on a real card
                self.init_polls = self.init_polls.saturating_add(1);
                if self.init_polls >= 2 { self.idle = false; }
                self.out.push_back(self.idle as u8);
            }
            (_, 58) => { let ocr: u32 = if self.idle { 0x00ff_8000 } else { 0xc0ff_8000 }; self.out.push_back(r1); self.out.extend(ocr.to_be_bytes()); }
            (_, 59) | (_, 16) | (true, 23) | (true, 42) => self.out.push_back(r1),
            (_, 32) => { self.erase.0 = arg; self.out.push_back(r1); }
            (_, 33) => { self.erase.1 = arg; self.out.push_back(r1); }
            (_, 38) => { self.erase_blocks(); self.out.extend([r1, 0x00]); }   // erase: R1b
            (_, 9) => { self.out.push_back(r1); let csd = self.csd(); self.queue_data(&csd); }
            (_, 10) => { self.out.push_back(r1); let cid = self.cid(); self.queue_data(&cid); }
            (true, 13) => { self.out.push_back(r1); let status = self.sd_status(); self.queue_data(&status); }
            (false, 13) => self.out.extend([r1, 0x00]),                // R2
            (true, 51) => { self.out.push_back(r1); self.queue_data(&SCR); }
            (_, 6) => { self.out.push_back(r1); let status = self.switch(arg); self.queue_data(&status); }
            (_, 12) => self.out.push_back(r1),                         // stop: the stuff byte is the N_CR byte
            (false, 17) => {
                if arg < blocks { self.out.push_back(r1); self.queue_block(arg); } else { self.out.push_back(r1 | 0x40); }
            }
            (false, 18) => {
                if arg < blocks { self.out.push_back(r1); self.read_multi = Some(arg); } else { self.out.push_back(r1 | 0x40); }
            }
            (false, 24) | (false, 25) => {
                if arg < blocks { self.out.push_back(r1); self.rx = Rx::WriteToken { block: arg, multi: index == 25 }; } else { self.out.push_back(r1 | 0x40); }
            }
            _ => self.out.push_back(r1 | 0x04),                        // illegal command
        }
    }

    // ------------------------------------------------------------ what both modes share
    /// SWITCH_FUNC (CMD6): the 512-bit status. Group 1 offers default and high speed (SDR25),
    /// which every SDHC card supports; the other groups only their default. Mode 1 (bit 31)
    /// switches to what the argument asks for where it is supported (specification 4.3.10).
    fn switch(&mut self, arg: u32) -> [u8; 64] {
        let mut s = [0u8; 64];
        s[1] = 0x64;                                                    // 100 mA at most
        for group in 0..6 { s[13 - 2 * group] = 0x01; s[12 - 2 * group] = 0x80; }   // function 0 and 15 of each group
        s[13] |= 0x02;                                                  // group 1: high speed
        let mut result = 0u32;
        for group in 0..6 {
            let want = (arg >> (4 * group)) & 0xf;
            let supported = want == 0 || (group == 0 && want == 1);
            let current = if group == 0 && self.high_speed { 1 } else { 0 };
            let got = if want == 0xf { current } else if supported { want } else { 0xf };
            result |= got << (4 * group);
        }
        // the selection: bits 399:376, group 6 first
        s[14] = (result >> 16) as u8; s[15] = (result >> 8) as u8; s[16] = result as u8;
        if arg & (1 << 31) != 0 && result & 0xf != 0xf { self.high_speed = result & 0xf == 1; }
        s
    }
    /// SD_STATUS (ACMD13): the bus width, the card's type and its allocation unit.
    fn sd_status(&self) -> [u8; 64] {
        let mut s = [0u8; 64];
        s[0] = if self.wide { 0x80 } else { 0x00 };                     // DAT_BUS_WIDTH
        s[8..12].copy_from_slice(&0x0400_0000u32.to_be_bytes());        // SPEED_CLASS 4 ... AU_SIZE
        s
    }
    /// ERASE (CMD38): the blocks from CMD32's to CMD33's read zeros (DATA_STAT_AFTER_ERASE is 0
    /// in the SCR).
    fn erase_blocks(&mut self) {
        let (first, last) = self.erase;
        let end = last.min(self.backing.blocks().saturating_sub(1));
        let zero = [0u8; BLOCK];
        for b in first..=end { if self.backing.write(b, &zero) { self.dirty = true; } }
    }

    // ------------------------------------------------------------ SD mode
    fn sd_reset(&mut self) { self.sd_state = SdState::Idle; self.rca = 0; self.wide = false; self.high_speed = false; self.sd_data = SdData::None; self.init_polls = 0; }

    /// The card status of an R1 response: the state the card was in when the command came, the
    /// host may send data, and whether an application command is expected.
    fn sd_status_word(&self, state: SdState, app: bool) -> u32 {
        (state as u32) << 9 | (matches!(state, SdState::Tran) as u32) << 8 | (app as u32) << 5
    }

    /// An SD-mode command with its argument; `None` when the card does not answer (a command
    /// that is illegal in its state, one addressed to another card, CMD0, or any command while
    /// it speaks SPI).
    pub fn sd_command(&mut self, index: u8, arg: u32) -> Option<esp_periph::sdmmc::Response> {
        use esp_periph::sdmmc::Response::{Long, Short};
        use SdState::*;
        if self.spi { return None; }
        let app = std::mem::take(&mut self.app);
        let state = self.sd_state;
        let ours = (arg >> 16) as u16 == self.rca;
        let blocks = self.backing.blocks();
        if self.log { eprintln!("[sd] {}CMD{} arg {:#010x} in {:?}", if app { "A" } else { "" }, index, arg, state); }
        self.commands += 1;
        let r1 = |c: &Self, app: bool| Some(Short(c.sd_status_word(state, app)));
        let long = |b: [u8; 16]| Long([3, 2, 1, 0].map(|i| u32::from_be_bytes(b[4 * i..4 * i + 4].try_into().unwrap())));
        let out_of_range = 1u32 << 31;
        match (app, index, state) {
            (_, 0, _) => { if arg != 0xf0f0_f0f0 { self.sd_reset(); } None }
            (_, 8, Idle) => Some(Short(arg & 0xfff)),
            (_, 55, Idle | Ready | Ident) => { self.app = true; r1(self, true) }
            (_, 55, _) if ours => { self.app = true; r1(self, true) }
            (true, 41, Idle) => {
                // an inquiry (no voltage window) only reports the OCR; the first real ACMD41
                // starts the card's power-up, which takes a poll or two
                if arg & 0x00ff_8000 != 0 { self.init_polls = self.init_polls.saturating_add(1); }
                let ready = self.init_polls >= 2;
                if ready { self.sd_state = Ready; }
                Some(Short(0x00ff_8000 | if ready { 0xc000_0000 } else { 0 }))
            }
            (false, 2, Ready) => { self.sd_state = Ident; Some(long(self.cid())) }
            (false, 3, Ident | Stby) => {
                self.rca = 0xb368;
                self.sd_state = Stby;
                let s = self.sd_status_word(state, false);
                Some(Short((self.rca as u32) << 16 | (s >> 8 & 0xc000) | (s >> 6 & 0x2000) | (s & 0x1fff)))
            }
            (false, 9, Stby) if ours => Some(long(self.csd())),
            (false, 10, Stby) if ours => Some(long(self.cid())),
            (false, 7, Stby) if ours => { self.sd_state = Tran; r1(self, false) }
            (false, 7, Tran | Data | Rcv | Prg) => { if !ours { self.sd_state = Stby; return None; } r1(self, false) }
            (false, 7, _) => None,
            (false, 13, Stby | Tran | Data | Rcv | Prg | Dis) if ours => r1(self, false),
            (false, 4, _) => None,                                       // SET_DSR: no response
            (false, 15, _) => { if ours { self.sd_state = SdState::Dis; } None }   // GO_INACTIVE (kept out of the way)
            (false, 12, Data | Rcv) => { self.sd_data = SdData::None; self.sd_state = Tran; r1(self, false) }
            (false, 16, Tran) => r1(self, false),
            (false, 17 | 18, Tran) => {
                if arg >= blocks { return Some(Short(self.sd_status_word(state, false) | out_of_range)); }
                self.sd_data = SdData::Read { block: arg, multi: index == 18 };
                self.sd_state = Data;
                r1(self, false)
            }
            (false, 24 | 25, Tran) => {
                if arg >= blocks { return Some(Short(self.sd_status_word(state, false) | out_of_range)); }
                self.sd_data = SdData::Write { block: arg, multi: index == 25 };
                self.sd_state = Rcv;
                r1(self, false)
            }
            (false, 6, Tran) => { let s = self.switch(arg); self.sd_data = SdData::Bytes(s.to_vec()); self.sd_state = Data; r1(self, false) }
            (false, 32, Tran) => { self.erase.0 = arg; r1(self, false) }
            (false, 33, Tran) => { self.erase.1 = arg; r1(self, false) }
            (false, 38, Tran) => { self.erase_blocks(); r1(self, false) }
            (true, 6, Tran) => { self.wide = arg & 3 == 2; r1(self, true) }
            (true, 13, Tran) => { let s = self.sd_status(); self.sd_data = SdData::Bytes(s.to_vec()); self.sd_state = Data; r1(self, true) }
            (true, 22, Tran) => { self.sd_data = SdData::Bytes((self.blocks_written as u32).to_be_bytes().to_vec()); self.sd_state = Data; r1(self, true) }
            (true, 23 | 42, Tran) => r1(self, true),
            (true, 51, Tran) => { self.sd_data = SdData::Bytes(SCR.to_vec()); self.sd_state = Data; r1(self, true) }
            // an application command the card does not have is taken as the plain one
            (true, _, _) => { self.commands -= 1; self.sd_command(index, arg) }
            _ => None,
        }
    }

    /// The data phase of the last SD-mode command, card to host: `len` bytes (whole blocks of a
    /// read; a multi-block read goes on from where the last one stopped until CMD12).
    pub fn sd_read_data(&mut self, len: usize) -> Vec<u8> {
        let mut out = Vec::with_capacity(len);
        match std::mem::replace(&mut self.sd_data, SdData::None) {
            SdData::Read { block, multi } => {
                let mut b = block;
                let mut buf = [0u8; BLOCK];
                while out.len() < len {
                    if !self.backing.read(b, &mut buf) { buf = [0; BLOCK]; } else { self.blocks_read += 1; }
                    out.extend_from_slice(&buf);
                    b = b.wrapping_add(1);
                    if !multi { break; }
                }
                if multi { self.sd_data = SdData::Read { block: b, multi }; } else { self.sd_state = SdState::Tran; }
            }
            SdData::Bytes(v) => { out = v; self.sd_state = SdState::Tran; }
            other => self.sd_data = other,
        }
        out.resize(len, 0);
        out
    }

    /// The data phase of the last SD-mode command, host to card.
    pub fn sd_write_data(&mut self, data: &[u8]) {
        let SdData::Write { block, multi } = self.sd_data else { return };
        let mut b = block;
        for chunk in data.chunks(BLOCK) {
            let mut buf = [0u8; BLOCK];
            buf[..chunk.len()].copy_from_slice(chunk);
            if self.backing.write(b, &buf) { self.blocks_written += 1; self.dirty = true; }
            b = b.wrapping_add(1);
            if !multi { break; }
        }
        if multi { self.sd_data = SdData::Write { block: b, multi }; } else { self.sd_data = SdData::None; self.sd_state = SdState::Tran; }
    }

    fn csd(&self) -> [u8; 16] {
        // CSD version 2.0: capacity = (C_SIZE + 1) × 512 KiB
        let c_size = (self.backing.blocks() / 1024).saturating_sub(1);
        let mut c = [0x40, 0x0e, 0x00, 0x32, 0x5b, 0x59, 0x00, (c_size >> 16) as u8 & 0x3f, (c_size >> 8) as u8, c_size as u8, 0x7f, 0x80, 0x0a, 0x40, 0x00, 0x00];
        c[15] = (crc7(&c[..15]) << 1) | 1;
        c
    }
    fn cid(&self) -> [u8; 16] {
        let s = self.serial.to_be_bytes();
        let mut c = [0x1b, b'S', b'M', b'E', b'M', b'U', b'S', b'D', 0x10, s[0], s[1], s[2], s[3], 0x01, 0xa6, 0x00];
        c[15] = (crc7(&c[..15]) << 1) | 1;
        c
    }
}

/// The SD Configuration Register: SD 3.0 (SD_SPEC 2, SD_SPEC3), CPRM, one or four data lines,
/// erased blocks read zeros.
const SCR: [u8; 8] = [0x02, 0x35, 0x80, 0x00, 0, 0, 0, 0];

// ---------------------------------------------------------------- a formatted card
/// An image of `bytes` with an MBR, one FAT16 partition starting at sector 2048, and an empty
/// root directory carrying `label`.
pub fn fat16_image(bytes: usize, label: &str) -> Vec<u8> {
    let total = (bytes / BLOCK) as u32;
    let mut img = vec![0u8; total as usize * BLOCK];
    let start = 2048u32.min(total / 8);
    let sectors = total - start;
    // the smallest cluster that keeps the cluster count within FAT16's range
    let mut spc = 4u32;
    while sectors / spc >= 65_525 && spc < 128 { spc *= 2; }
    let (reserved, fats, root_entries) = (1u32, 2u32, 512u32);
    let root_sectors = root_entries * 32 / BLOCK as u32;
    let fat_sectors = (sectors - reserved - root_sectors).div_ceil(256 * spc + fats);
    let put16 = |b: &mut [u8], o: usize, v: u32| b[o..o + 2].copy_from_slice(&(v as u16).to_le_bytes());
    let put32 = |b: &mut [u8], o: usize, v: u32| b[o..o + 4].copy_from_slice(&v.to_le_bytes());

    // master boot record: one partition, FAT16 with LBA addressing
    {
        let mbr = &mut img[..BLOCK];
        let e = 446;
        mbr[e] = 0x00; mbr[e + 1..e + 4].copy_from_slice(&[0xfe, 0xff, 0xff]);
        mbr[e + 4] = 0x0e; mbr[e + 5..e + 8].copy_from_slice(&[0xfe, 0xff, 0xff]);
        put32(mbr, e + 8, start); put32(mbr, e + 12, sectors);
        mbr[510] = 0x55; mbr[511] = 0xaa;
    }
    let base = start as usize * BLOCK;
    let mut name = [b' '; 11];
    for (i, c) in label.bytes().take(11).enumerate() { name[i] = c.to_ascii_uppercase(); }
    {
        let bs = &mut img[base..base + BLOCK];
        bs[..3].copy_from_slice(&[0xeb, 0x3c, 0x90]);
        bs[3..11].copy_from_slice(b"MSDOS5.0");
        put16(bs, 11, BLOCK as u32); bs[13] = spc as u8; put16(bs, 14, reserved); bs[16] = fats as u8; put16(bs, 17, root_entries);
        put16(bs, 19, if sectors < 65_536 { sectors } else { 0 }); bs[21] = 0xf8; put16(bs, 22, fat_sectors);
        put16(bs, 24, 63); put16(bs, 26, 255); put32(bs, 28, start); put32(bs, 32, if sectors < 65_536 { 0 } else { sectors });
        bs[36] = 0x80; bs[38] = 0x29; put32(bs, 39, 0x4d35_c0de);
        bs[43..54].copy_from_slice(&name);
        bs[54..62].copy_from_slice(b"FAT16   ");
        bs[510] = 0x55; bs[511] = 0xaa;
    }
    for f in 0..fats {
        let o = base + ((reserved + f * fat_sectors) as usize) * BLOCK;
        img[o..o + 4].copy_from_slice(&[0xf8, 0xff, 0xff, 0xff]);
    }
    // the volume label is also the first root directory entry
    let root = base + ((reserved + fats * fat_sectors) as usize) * BLOCK;
    img[root..root + 11].copy_from_slice(&name);
    img[root + 11] = 0x08;
    img
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Send a command and return the bytes that follow it until the card idles for `tail` bytes.
    fn command(c: &mut SdCard, index: u8, arg: u32, tail: usize) -> Vec<u8> {
        let mut frame = vec![0x40 | index];
        frame.extend(arg.to_be_bytes());
        frame.push((crc7(&frame) << 1) | 1);
        for b in frame { c.xfer(b); }
        (0..tail).map(|_| c.xfer(0xff)).collect()
    }
    fn r1(bytes: &[u8]) -> u8 { *bytes.iter().find(|b| **b & 0x80 == 0).expect("no response") }
    fn init(c: &mut SdCard) {
        assert_eq!(r1(&command(c, 0, 0, 2)), 0x01);
        assert_eq!(command(c, 8, 0x1aa, 6)[1..6], [0x01, 0, 0, 0x01, 0xaa]);
        loop {
            command(c, 55, 0, 2);
            if r1(&command(c, 41, 0x4000_0000, 2)) == 0 { break; }
        }
        assert_eq!(command(c, 58, 0, 6)[1..6], [0x00, 0xc0, 0xff, 0x80, 0x00], "ready, high capacity");
    }

    #[test]
    fn checksums_match_the_specification_examples() {
        assert_eq!(crc7(&[0x40, 0, 0, 0, 0]), 0x4a, "CMD0");
        assert_eq!(crc7(&[0x51, 0, 0, 0, 0]), 0x2a, "CMD17");
        assert_eq!(crc16(&[0xff; 512]), 0x7fa1);
    }

    #[test]
    fn a_block_written_is_the_block_read_back() {
        let mut c = SdCard::new(Backing::Memory(vec![0; 64 * BLOCK]));
        init(&mut c);
        assert_eq!(r1(&command(&mut c, 24, 5, 2)), 0);
        c.xfer(0xff); c.xfer(0xfe);
        for i in 0..BLOCK { c.xfer(i as u8); }
        c.xfer(0); c.xfer(0);
        assert_eq!(c.xfer(0xff) & 0x1f, 0x05, "data accepted");
        while c.xfer(0xff) != 0xff {}
        let reply = command(&mut c, 17, 5, 4 + BLOCK + 2 + 2);
        let token = reply.iter().position(|&b| b == 0xfe).unwrap();
        let data = &reply[token + 1..token + 1 + BLOCK];
        assert!(data.iter().enumerate().all(|(i, &b)| b == i as u8));
        assert_eq!(u16::from_be_bytes([reply[token + 1 + BLOCK], reply[token + 2 + BLOCK]]), crc16(data));
        assert!(c.take_dirty() && !c.take_dirty());
        assert_eq!(r1(&command(&mut c, 17, 64, 2)), 0x40, "past the end: parameter error");
    }

    #[test]
    fn multi_block_read_runs_until_stopped() {
        let mut image = vec![0u8; 8 * BLOCK];
        for (i, block) in image.chunks_mut(BLOCK).enumerate() { block.fill(i as u8); }
        let mut c = SdCard::new(Backing::Memory(image));
        init(&mut c);
        let stream = command(&mut c, 18, 2, 3 * (BLOCK + 4));
        let tokens: Vec<usize> = stream.iter().enumerate().filter(|(i, &b)| b == 0xfe && stream.get(i + 1) != Some(&0xfe)).map(|(i, _)| i).collect();
        assert!(tokens.len() >= 2);
        assert_eq!((stream[tokens[0] + 1], stream[tokens[1] + 1]), (2, 3));
        assert_eq!(r1(&command(&mut c, 12, 0, 2)), 0);
        assert_eq!(c.xfer(0xff), 0xff, "the stream stopped");
    }

    #[test]
    fn the_formatted_card_carries_a_fat16_volume() {
        let img = fat16_image(64 << 20, "m5emu sd");
        assert_eq!(&img[510..512], [0x55, 0xaa]);
        let start = u32::from_le_bytes(img[454..458].try_into().unwrap()) as usize * BLOCK;
        assert_eq!(&img[start + 54..start + 62], b"FAT16   ");
        assert_eq!(&img[start + 43..start + 54], b"M5EMU SD   ");
        let (spc, fat) = (img[start + 13] as u32, u16::from_le_bytes([img[start + 22], img[start + 23]]) as u32);
        let sectors = u32::from_le_bytes(img[start + 32..start + 36].try_into().unwrap());
        let clusters = (sectors - 1 - 2 * fat - 32) / spc;
        assert!((4085..65_525).contains(&clusters), "{clusters} clusters is FAT16");
        assert!(fat * 256 >= clusters + 2, "the FAT covers every cluster");
    }

    /// The R1 card status's CURRENT_STATE.
    fn state_of(r: Option<esp_periph::sdmmc::Response>) -> u32 {
        match r { Some(esp_periph::sdmmc::Response::Short(v)) => (v >> 9) & 0xf, other => panic!("no R1: {other:?}") }
    }
    /// SD-mode identification as ESP-IDF's `sdmmc_card_init` runs it; returns the RCA.
    fn sd_init(c: &mut SdCard) -> u32 {
        use esp_periph::sdmmc::Response::{Long, Short};
        assert_eq!(c.sd_command(0, 0), None, "CMD0 has no response");
        assert_eq!(c.sd_command(8, 0x1aa), Some(Short(0x1aa)));
        assert_eq!(c.sd_command(5, 0), None, "a memory card is not an SDIO card");
        let ocr = loop {
            c.sd_command(55, 0).unwrap();
            let Some(Short(ocr)) = c.sd_command(41, 0x40ff_8000) else { panic!() };
            if ocr & (1 << 31) != 0 { break ocr; }
        };
        assert_ne!(ocr & (1 << 30), 0, "high capacity");
        let Some(Long(cid)) = c.sd_command(2, 0) else { panic!() };
        assert_eq!(cid[3] >> 24, 0x1b, "manufacturer in CID bits 127:120");
        let Some(Short(r6)) = c.sd_command(3, 0) else { panic!() };
        let rca = r6 & 0xffff_0000;
        let Some(Long(csd)) = c.sd_command(9, rca) else { panic!() };
        assert_eq!(csd[3] >> 30, 1, "CSD version 2.0");
        assert_eq!(c.sd_command(9, rca ^ 0x10000), None, "another card's address");
        assert_eq!(state_of(c.sd_command(7, rca)), SdState::Stby as u32);
        assert_eq!(c.sd_state(), SdState::Tran);
        rca
    }

    #[test]
    fn sd_mode_identifies_selects_and_moves_blocks() {
        let mut c = SdCard::new(Backing::Memory(vec![0; 64 * BLOCK]));
        let rca = sd_init(&mut c);
        // ACMD51: the SCR on DAT, then four data lines
        c.sd_command(55, rca).unwrap();
        c.sd_command(51, 0).unwrap();
        assert_eq!(c.sd_read_data(8), SCR);
        c.sd_command(55, rca).unwrap();
        c.sd_command(6, 2).unwrap();
        assert_eq!(c.bus_width(), 4);
        // high speed: supported and switched to
        c.sd_command(6, 0x80ff_fff1).unwrap();
        let s = c.sd_read_data(64);
        assert_eq!((s[13] & 0x02, s[16] & 0x0f), (0x02, 1));
        // a multi-block write, then reading one of its blocks back
        c.sd_command(25, 3).unwrap();
        let data: Vec<u8> = (0..2 * BLOCK).map(|i| (i / 7) as u8).collect();
        c.sd_write_data(&data);
        assert_eq!(state_of(c.sd_command(12, 0)), SdState::Rcv as u32);
        assert_eq!(c.sd_command(17, 4).map(|_| c.sd_read_data(BLOCK)).unwrap(), &data[BLOCK..]);
        assert_eq!(state_of(c.sd_command(13, rca)), SdState::Tran as u32);
        assert_eq!(c.blocks_written, 2);
        // erase clears
        c.sd_command(32, 3).unwrap(); c.sd_command(33, 4).unwrap(); c.sd_command(38, 0).unwrap();
        c.sd_command(17, 4).unwrap();
        assert!(c.sd_read_data(BLOCK).iter().all(|&b| b == 0));
    }

    #[test]
    fn cmd0_over_spi_puts_the_card_in_spi_mode_until_power_is_lost() {
        let mut c = SdCard::new(Backing::Memory(vec![0; 64 * BLOCK]));
        init(&mut c);
        assert!(c.spi_mode());
        assert_eq!(c.sd_command(8, 0x1aa), None, "deaf to SD mode");
        c.power_cycle();
        sd_init(&mut c);
    }
}

