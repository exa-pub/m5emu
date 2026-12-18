//! An SDHC card in SPI mode, from the SD Physical Layer Simplified Specification: the command
//! set a FAT driver uses (identification, single- and multi-block read and write, status,
//! SCR / CSD / CID), with correct CRC16 on data because hosts check it. The card is exchanged
//! one byte at a time, full duplex — `peek()` is what it shifts out during the next byte,
//! `xfer()` completes that byte with what the host sent.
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
                 read_multi: None, serial: 0x4d35_c0de, blocks_read: 0, blocks_written: 0, commands: 0, dirty: false, log: false }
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
    }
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
            (_, 0) => { self.idle = true; self.init_polls = 0; self.rx = Rx::Command; self.out.push_back(0x01); }
            (_, 8) => { self.out.extend([r1, 0x00, 0x00, (arg >> 8) as u8 & 0x0f, arg as u8]); }
            (_, 55) => { self.app = true; self.out.push_back(r1); }
            (true, 41) | (false, 1) => {
                // initialisation takes a poll or two, as it does on a real card
                self.init_polls = self.init_polls.saturating_add(1);
                if self.init_polls >= 2 { self.idle = false; }
                self.out.push_back(self.idle as u8);
            }
            (_, 58) => { let ocr: u32 = if self.idle { 0x00ff_8000 } else { 0xc0ff_8000 }; self.out.push_back(r1); self.out.extend(ocr.to_be_bytes()); }
            (_, 59) | (_, 16) | (true, 23) | (true, 42) | (_, 32) | (_, 33) => self.out.push_back(r1),
            (_, 38) => self.out.extend([r1, 0x00]),                    // erase: R1b
            (_, 9) => { self.out.push_back(r1); let csd = self.csd(); self.queue_data(&csd); }
            (_, 10) => { self.out.push_back(r1); let cid = self.cid(); self.queue_data(&cid); }
            (true, 13) => { self.out.push_back(r1); let mut status = [0u8; 64]; status[8..12].copy_from_slice(&0x0400_0000u32.to_be_bytes()); self.queue_data(&status); }
            (false, 13) => self.out.extend([r1, 0x00]),                // R2
            (true, 51) => { self.out.push_back(r1); self.queue_data(&[0x02, 0x35, 0x80, 0x00, 0, 0, 0, 0]); }
            (_, 6) => {
                // SWITCH_FUNC: 512-bit status; only the default function of each group exists
                self.out.push_back(r1);
                let mut status = [0u8; 64];
                status[1] = 0x64;
                for group in 0..6 { status[3 + 2 * group] = 0x01; }
                self.queue_data(&status);
            }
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
}
