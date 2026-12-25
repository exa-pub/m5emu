//! The SPI controller of the classic ESP32 (soc/spi_reg.h), four instances of one IP: SPI0
//! feeds the flash cache, SPI1 runs commands on the same flash / PSRAM bus, SPI2 (HSPI) and
//! SPI3 (VSPI) are general purpose and carry their own DMA link registers.
//!
//! A transaction is the "USR" sequence the register file describes — command, address, dummy
//! clocks, data out, data in — or, on the flash controllers, one of the legacy single-bit
//! commands the ROM still uses (READ, RDID, PP, SE ...). The model decodes it here; the bus
//! executes it against the flash and PSRAM arrays (`execute_memory`) or hands it to the board
//! (`take_transfer` / `finish_transfer`), moving DMA data through guest memory itself.
use esp_periph::{Device, DirtyMem, RegRam, WriteEffect};

pub const CMD_USR: u32 = 1 << 18;
const USER_COMMAND: u32 = 1 << 31;
const USER_ADDR: u32 = 1 << 30;
const USER_DUMMY: u32 = 1 << 29;
const USER_MISO: u32 = 1 << 28;
const USER_MOSI: u32 = 1 << 27;
const USER_MOSI_HIGHPART: u32 = 1 << 25;
const USER_MISO_HIGHPART: u32 = 1 << 24;
const USER_DOUTDIN: u32 = 1 << 0;
const SLAVE_TRANS_DONE: u32 = 1 << 4;
const SLAVE_TRANS_INTEN: u32 = 1 << 9;
const LINK_START: u32 = 1 << 29;
const LINK_STOP: u32 = 1 << 28;

/// One USR transaction of a general-purpose controller, decoded from the registers.
#[derive(Clone, Debug, Default, PartialEq, Eq, emu_snap::Snap)]
pub struct Transfer {
    /// command then address, packed MSB first
    pub pre: Vec<u8>,
    pub pre_bits: usize,
    pub dummy_bits: usize,
    /// data out, from the W registers; empty when it comes through DMA
    pub tx: Vec<u8>,
    pub tx_bits: usize,
    pub rx_bits: usize,
    pub full_duplex: bool,
    /// the data comes in on MISO, not on the MOSI line (USER.SIO, 16) or on several lines
    /// (CTRL.FREAD_DUAL 14, _QUAD 20, _DIO 23, _QIO 24)
    pub single_miso: bool,
    /// first descriptor of the outgoing chain when the data phase is DMA
    pub tx_dma: Option<u32>,
    /// first descriptor of the incoming chain when the read phase is DMA
    pub rx_dma: Option<u32>,
    /// chip selects the controller asserts for this transaction (CSn_DIS clear)
    pub cs: [bool; 3],
    /// PIN.CS_KEEP_ACTIVE (bit 30, esp-idf soc/esp32 spi_reg.h): the selection outlasts the transaction
    pub cs_keep: bool,
}

#[derive(emu_snap::Snap)]
pub struct Spi {
    pub index: u8,
    pub regs: RegRam,
    pub w: [u32; 16],
    /// CMD value written and not yet executed
    pub pending: u32,
    /// status registers of the flash chip (SR1 low byte, SR2 high); meaningful on SPI0 / SPI1
    pub status: u16,
    pub jedec: [u8; 3],
    /// (memory, offset, length) ranges the last memory command changed
    pub dirty: Vec<(DirtyMem, usize, usize)>,
    tx_dma: bool,
    rx_dma: bool,
    pub transfers: u64,
    pub log: bool,
}

/// The low `bits` bits of `value`, most significant first, appended to `out` at bit `*len`.
fn push_bits(out: &mut Vec<u8>, len: &mut usize, value: u32, bits: usize) {
    for i in (0..bits).rev() {
        if *len % 8 == 0 { out.push(0); }
        if value & (1 << i) != 0 { *out.last_mut().unwrap() |= 0x80 >> (*len % 8); }
        *len += 1;
    }
}

impl Spi {
    pub fn new(index: u8) -> Self {
        let mut s = Spi { index, regs: RegRam::new(), w: [0; 16], pending: 0, status: 0x0200, jedec: [0xef, 0x40, 0x18], dirty: Vec::new(),
                          tx_dma: false, rx_dma: false, transfers: 0, log: false };
        s.regs.write(0x1c, 0x8000_0040);                   // USER: command phase, clock edge
        s.regs.write(0x20, 0x5fff_0000);                   // USER1: 24 address bits
        s.regs.write(0x24, 0x7000_0000);                   // USER2: 8 command bits
        s.regs.write(0x34, 0x0000_0006);                   // PIN: CS0 active, CS1 / CS2 disabled
        s.regs.write(0x18, 0x8000_3043);                   // CLOCK
        s
    }
    pub fn is_memory(&self) -> bool { self.index < 2 }
    pub fn irq(&self) -> bool { let s = self.regs.read(0x38); s & SLAVE_TRANS_DONE != 0 && s & SLAVE_TRANS_INTEN != 0 }

    pub fn read(&mut self, off: u32) -> u32 {
        match off {
            0x00 => self.pending,                           // cleared as the transaction executes
            0x10 if self.is_memory() => (self.regs.read(off) & 0xffff_0000) | self.status as u32,
            0x80..=0xbc => self.w[((off - 0x80) / 4) as usize],
            0x3fc => 0x0160_4270,
            // ADDR, CTRL, RD_STATUS, CLOCK .. MISO_DLEN, PIN, SLAVE, the DMA links and raw interrupts: kept and used
            0x04 | 0x08 | 0x10 | 0x18..=0x2c | 0x34 | 0x38 | 0x104 | 0x108 | 0x114 => self.regs.read(off),
            _ => self.regs.fallback_read(off),
        }
    }
    /// True when the write started a transaction for the bus to execute.
    pub fn write(&mut self, off: u32, v: u32) -> bool {
        match off {
            0x00 => { self.pending = v & 0xfffc_0000; return self.pending != 0; }
            0x80..=0xbc => self.w[((off - 0x80) / 4) as usize] = v,
            0x100 => { if v & (1 << 3) != 0 { self.tx_dma = false; } if v & (1 << 2) != 0 { self.rx_dma = false; } self.regs.write(off, v); }
            0x104 => { self.tx_dma = v & LINK_START != 0 && v & LINK_STOP == 0; self.regs.write(off, v & !(LINK_START | LINK_STOP)); }
            0x108 => { self.rx_dma = v & LINK_START != 0 && v & LINK_STOP == 0; self.regs.write(off, v & !(LINK_START | LINK_STOP)); }
            0x11c => { let raw = self.regs.read(0x114) & !v; self.regs.write(0x114, raw); }
            0x04 | 0x08 | 0x10 | 0x18..=0x2c | 0x34 | 0x38 | 0x114 => self.regs.write(off, v),
            _ => self.regs.fallback_write(off, v),
        }
        false
    }

    fn w_bytes(&self, from_word: usize, n: usize) -> Vec<u8> { (0..n).map(|i| (self.w[(from_word + i / 4) & 15] >> ((i % 4) * 8)) as u8).collect() }
    fn set_w_bytes(&mut self, from_word: usize, data: &[u8]) {
        for (i, &b) in data.iter().enumerate().take(64 - from_word * 4) {
            let w = &mut self.w[from_word + i / 4];
            *w = (*w & !(0xff << ((i % 4) * 8))) | ((b as u32) << ((i % 4) * 8));
        }
    }
    fn user(&self) -> u32 { self.regs.read(0x1c) }
    fn command_bits(&self) -> usize { if self.user() & USER_COMMAND != 0 { ((self.regs.read(0x24) >> 28) + 1) as usize } else { 0 } }
    fn address_bits(&self) -> usize { if self.user() & USER_ADDR != 0 { (((self.regs.read(0x20) >> 26) & 0x3f) + 1) as usize } else { 0 } }
    fn dummy_bits(&self) -> usize { if self.user() & USER_DUMMY != 0 { ((self.regs.read(0x20) & 0xff) + 1) as usize } else { 0 } }
    fn mosi_bits(&self) -> usize { if self.user() & USER_MOSI != 0 { ((self.regs.read(0x28) & 0xff_ffff) + 1) as usize } else { 0 } }
    fn miso_bits(&self) -> usize { if self.user() & USER_MISO != 0 { ((self.regs.read(0x2c) & 0xff_ffff) + 1) as usize } else { 0 } }
    /// The command as it goes out: bits 7..0 of the value first, then 15..8.
    fn command_word(&self) -> u32 { let v = self.regs.read(0x24) & 0xffff; ((v & 0xff) << 8) | (v >> 8) }

    fn done(&mut self) {
        self.pending = 0;
        self.transfers += 1;
        let s = self.regs.read(0x38);
        self.regs.write(0x38, s | SLAVE_TRANS_DONE);
    }

    // ---------------------------------------------------------------- general purpose (SPI2 / SPI3)
    /// Decode the pending USR transaction. `None` when nothing a board could see is pending.
    pub fn take_transfer(&mut self) -> Option<Transfer> {
        if self.pending & CMD_USR == 0 { if self.pending != 0 { self.done(); } return None; }
        let user = self.user();
        let mut t = Transfer::default();
        let cbits = self.command_bits();
        if cbits > 0 { push_bits(&mut t.pre, &mut t.pre_bits, self.command_word() >> (16 - cbits.min(16)), cbits.min(16)); }
        let abits = self.address_bits();
        if abits > 0 { push_bits(&mut t.pre, &mut t.pre_bits, self.regs.read(0x04) >> (32 - abits.min(32)), abits.min(32)); }
        t.dummy_bits = self.dummy_bits();
        t.tx_bits = self.mosi_bits();
        t.rx_bits = self.miso_bits();
        t.full_duplex = user & USER_DOUTDIN != 0;
        t.single_miso = user & 1 << 16 == 0 && self.regs.read(0x08) & (1 << 14 | 1 << 20 | 3 << 23) == 0;
        if t.tx_bits > 0 {
            if self.tx_dma { t.tx_dma = Some(crate::periph::DMA_ADDR_BASE | (self.regs.read(0x104) & 0xf_ffff)); }
            else { t.tx = self.w_bytes(if user & USER_MOSI_HIGHPART != 0 { 8 } else { 0 }, t.tx_bits.div_ceil(8).min(64)); }
        }
        if t.rx_bits > 0 && self.rx_dma { t.rx_dma = Some(crate::periph::DMA_ADDR_BASE | (self.regs.read(0x108) & 0xf_ffff)); }
        let pin = self.regs.read(0x34);
        t.cs = [pin & 1 == 0, pin & 2 == 0, pin & 4 == 0];
        t.cs_keep = pin & (1 << 30) != 0;
        if self.log { eprintln!("[spi{}] usr pre {} bits {:02x?} dummy {} tx {} bits{} {:02x?} rx {} bits{}{}", self.index, t.pre_bits, t.pre, t.dummy_bits, t.tx_bits, if t.tx_dma.is_some() { " (dma)" } else { "" },
                                &t.tx[..t.tx.len().min(8)], t.rx_bits, if t.rx_dma.is_some() { " (dma)" } else { "" }, if t.full_duplex { " full duplex" } else { "" }); }
        Some(t)
    }
    /// The transaction is over; `rx` is what was sampled, for the W registers unless DMA took it.
    pub fn finish_transfer(&mut self, t: &Transfer, rx: &[u8]) {
        if t.rx_bits > 0 && t.rx_dma.is_none() {
            let first = if self.user() & USER_MISO_HIGHPART != 0 { 8 } else { 0 };
            self.set_w_bytes(first, &rx[..rx.len().min(t.rx_bits.div_ceil(8))]);
        }
        // a started link serves one transaction: with its list consumed, data comes from the W registers again
        if t.tx_dma.is_some() { self.tx_dma = false; }
        if t.rx_dma.is_some() { self.rx_dma = false; }
        // DMA interrupt raw bits: IN_DONE, IN_SUC_EOF, OUT_DONE, OUT_EOF, OUT_TOTAL_EOF
        let mut raw = self.regs.read(0x114);
        if t.tx_dma.is_some() { raw |= (1 << 6) | (1 << 7) | (1 << 8); }
        if t.rx_dma.is_some() { raw |= (1 << 3) | (1 << 5); }
        self.regs.write(0x114, raw);
        self.done();
    }

    // ---------------------------------------------------------------- flash and PSRAM (SPI0 / SPI1)
    /// Run the pending command against the memory chips: flash on CS0, PSRAM on CS1.
    pub fn execute_memory(&mut self, flash: &mut [u8], psram: &mut [u8]) {
        let cmd = self.pending;
        if cmd & CMD_USR != 0 {
            let c = if self.command_bits() > 0 { (self.regs.read(0x24) & 0xff) as u8 } else { 0 };
            let abits = self.address_bits();
            // the address is left-aligned in SPI_ADDR; flash and PSRAM both take its top 24 bits
            let addr = (if abits == 0 { 0 } else if abits >= 24 { self.regs.read(0x04) >> 8 } else { self.regs.read(0x04) >> (32 - abits) }) as usize;
            let user = self.user();
            let mosi = self.w_bytes(if user & USER_MOSI_HIGHPART != 0 { 8 } else { 0 }, self.mosi_bits().div_ceil(8).min(64));
            let miso_len = self.miso_bits().div_ceil(8).min(64);
            let pin = self.regs.read(0x34);
            let to_psram = pin & 1 != 0 && pin & 2 == 0;
            // PSRAM driven with the delayed clock: two idle clocks stand where the command phase is, and
            // the command byte goes out as the first of a 32-bit address phase
            let (c, addr) = if to_psram && self.command_bits() < 8 && abits == 32 { let word = self.regs.read(0x04); ((word >> 24) as u8, (word & 0xff_ffff) as usize) } else { (c, addr) };
            if self.log { eprintln!("[spi{}] {} cmd {:#04x} ({} bits) addr {:#08x} ({} bits) dummy {} mosi {} miso {}", self.index, if to_psram { "psram" } else { "flash" }, c, self.command_bits(), addr, abits, self.dummy_bits(), mosi.len(), miso_len); }
            let rx = if to_psram { self.psram_command(c, addr, &mosi, miso_len, psram) } else { self.flash_command(c, addr, abits > 0, &mosi, miso_len, flash) };
            if miso_len > 0 {
                let first = if user & USER_MISO_HIGHPART != 0 { 8 } else { 0 };
                let mut data = rx; data.resize(miso_len, 0);
                self.set_w_bytes(first, &data);
            }
        } else {
            self.legacy_command(cmd, flash);
        }
        self.done();
    }

    fn erase(&mut self, flash: &mut [u8], start: usize, len: usize) {
        if self.status & 0x02 == 0 { return; }
        let end = (start + len).min(flash.len());
        if start < end { flash[start..end].fill(0xff); self.dirty.push((DirtyMem::Flash, start, end - start)); }
        self.status &= !0x02;
    }
    fn program(&mut self, flash: &mut [u8], addr: usize, data: &[u8]) {
        if self.status & 0x02 == 0 { return; }
        let mut n = 0;
        for (i, &b) in data.iter().enumerate() { if let Some(cell) = flash.get_mut(addr + i) { *cell &= b; n = i + 1; } }
        if n > 0 { self.dirty.push((DirtyMem::Flash, addr, n)); }
        self.status &= !0x02;
    }
    fn flash_read(flash: &[u8], addr: usize, n: usize) -> Vec<u8> { (0..n).map(|i| flash.get(addr + i).copied().unwrap_or(0xff)).collect() }

    /// A command in the flash chip's own language (Winbond-style serial NOR).
    fn flash_command(&mut self, c: u8, addr: usize, has_addr: bool, mosi: &[u8], miso: usize, flash: &mut [u8]) -> Vec<u8> {
        match c {
            0x03 | 0x0b | 0x3b | 0x6b | 0xbb | 0xeb => Self::flash_read(flash, addr, miso),
            0x9f => self.jedec.to_vec(),
            0x90 | 0xab if has_addr || c == 0x90 => vec![self.jedec[0], self.jedec[2].wrapping_sub(1)],
            0xab => vec![self.jedec[2].wrapping_sub(1)],
            0x4b => vec![0x4d, 0x35, 0x45, 0x4d, 0x55, 0x00, 0x00, 0x01],
            0x5a => vec![0xff; miso],                       // no SFDP table
            0x05 => vec![self.status as u8; miso.max(1)],
            0x35 => vec![(self.status >> 8) as u8; miso.max(1)],
            0x15 => vec![0x60; miso.max(1)],
            0x06 => { self.status |= 0x02; Vec::new() }
            0x04 => { self.status &= !0x02; Vec::new() }
            0x50 => { self.status |= 0x02; Vec::new() }     // volatile status register write enable
            0x01 => {
                if self.status & 0x02 != 0 {
                    let high = mosi.get(1).map_or(self.status & 0xff00, |&b| (b as u16) << 8);
                    self.status = high | (mosi.first().copied().unwrap_or(0) as u16 & 0xfc);
                }
                Vec::new()
            }
            0x31 => { if self.status & 0x02 != 0 { self.status = (self.status & 0x00fc) | ((mosi.first().copied().unwrap_or(0) as u16) << 8); } Vec::new() }
            0x11 => { self.status &= !0x02; Vec::new() }
            0x02 | 0x32 => { self.program(flash, addr, mosi); Vec::new() }
            0x20 => { self.erase(flash, addr & !0xfff, 0x1000); Vec::new() }
            0x52 => { self.erase(flash, addr & !0x7fff, 0x8000); Vec::new() }
            0xd8 => { self.erase(flash, addr & !0xffff, 0x1_0000); Vec::new() }
            0xc7 | 0x60 => { let n = flash.len(); self.erase(flash, 0, n); Vec::new() }
            _ => vec![0; miso],                             // reset, suspend / resume, power down: nothing to answer
        }
    }

    /// A command to the PSRAM (ESP-PSRAM64H): identification and SPI-mode access; the cache
    /// reaches the array through the MMU, not through here.
    fn psram_command(&mut self, c: u8, addr: usize, mosi: &[u8], miso: usize, psram: &mut [u8]) -> Vec<u8> {
        if psram.is_empty() { return vec![0xff; miso]; }
        match c {
            // manufacturer, known-good-die, then the EID whose top three bits give the density (2 = 64 Mbit)
            0x9f => { let density = match psram.len() { 0..=0x20_0000 => 0x06, 0x20_0001..=0x40_0000 => 0x26 | 0x20, _ => 0x46 }; vec![0x0d, 0x5d, density, 0x52, 0xa2, 0x64, 0x31, 0x91] }
            0x03 | 0x0b | 0xeb => (0..miso).map(|i| psram.get(addr + i).copied().unwrap_or(0)).collect(),
            0x02 | 0x38 => {
                let mut n = 0;
                for (i, &b) in mosi.iter().enumerate() { if let Some(cell) = psram.get_mut(addr + i) { *cell = b; n = i + 1; } }
                if n > 0 { self.dirty.push((DirtyMem::Psram, addr, n)); }
                Vec::new()
            }
            _ => vec![0; miso],                             // reset, QPI enter / exit, burst length
        }
    }

    /// The single-bit commands of SPI_CMD the ROM uses: the controller builds the flash
    /// command itself, with the address in ADDR[23:0] and a byte count in ADDR[31:24].
    fn legacy_command(&mut self, cmd: u32, flash: &mut [u8]) {
        let addr_reg = self.regs.read(0x04);
        let (addr, count) = ((addr_reg & 0xff_ffff) as usize, (addr_reg >> 24) as usize);
        if cmd & (1 << 31) != 0 { let n = if count == 0 { 64 } else { count.min(64) }; let d = Self::flash_read(flash, addr, n); self.set_w_bytes(0, &d); }     // READ
        if cmd & (1 << 30) != 0 { self.status |= 0x02; }                                                                                                     // WREN
        if cmd & (1 << 29) != 0 { self.status &= !0x02; }                                                                                                    // WRDI
        if cmd & (1 << 28) != 0 { let j = self.jedec; self.w[0] = u32::from_le_bytes([j[0], j[1], j[2], 0]); }                                               // RDID
        // RDSR (27): RD_STATUS reads the chip's status live
        if cmd & (1 << 26) != 0 { if self.status & 0x02 != 0 { self.status = (self.regs.read(0x10) & 0xfffc) as u16; } }                                     // WRSR
        if cmd & (1 << 25) != 0 { let d = self.w_bytes(0, count.min(64)); self.program(flash, addr, &d); }                                                   // PP
        if cmd & (1 << 24) != 0 { self.erase(flash, addr & !0xfff, 0x1000); }                                                                                // SE
        if cmd & (1 << 23) != 0 { self.erase(flash, addr & !0xffff, 0x1_0000); }                                                                             // BE
        if cmd & (1 << 22) != 0 { let n = flash.len(); self.erase(flash, 0, n); }                                                                            // CE
    }
}

impl Device for Spi {
    fn read(&mut self, off: u32) -> u32 { Spi::read(self, off) }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect { if Spi::write(self, off, v) { WriteEffect::SPI_EXEC } else { WriteEffect::NONE } }
    fn irq_sources(&self) -> u64 { self.irq() as u64 }
    fn debug(&mut self, on: bool) { self.log = on; }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A USR command the way esp_flash builds one: 8-bit command, optional 24-bit address.
    fn usr(s: &mut Spi, c: u8, addr: Option<u32>, mosi: &[u8], miso: usize, flash: &mut [u8], psram: &mut [u8]) -> Vec<u8> {
        let mut user = USER_COMMAND;
        s.write(0x24, (7 << 28) | c as u32);
        if let Some(a) = addr { user |= USER_ADDR; s.write(0x20, 23 << 26); s.write(0x04, a << 8); }
        if !mosi.is_empty() { user |= USER_MOSI; s.write(0x28, mosi.len() as u32 * 8 - 1); s.set_w_bytes(0, mosi); }
        if miso > 0 { user |= USER_MISO; s.write(0x2c, miso as u32 * 8 - 1); }
        s.write(0x1c, user);
        assert!(s.write(0x00, CMD_USR));
        s.execute_memory(flash, psram);
        assert_eq!(s.read(0x00), 0, "USR clears when the transaction is done");
        s.w_bytes(0, miso)
    }

    #[test]
    fn flash_identifies_programs_only_when_enabled_and_erases() {
        let (mut s, mut flash, mut psram) = (Spi::new(1), vec![0xffu8; 0x4000], vec![0u8; 0]);
        assert_eq!(usr(&mut s, 0x9f, None, &[], 3, &mut flash, &mut psram), [0xef, 0x40, 0x18]);
        usr(&mut s, 0x02, Some(0x1000), &[1, 2, 3, 4], 0, &mut flash, &mut psram);
        assert_eq!(flash[0x1000], 0xff, "no write enable latch: ignored");
        usr(&mut s, 0x06, None, &[], 0, &mut flash, &mut psram);
        assert_eq!(usr(&mut s, 0x05, None, &[], 1, &mut flash, &mut psram)[0] & 2, 2);
        usr(&mut s, 0x02, Some(0x1000), &[1, 2, 3, 4], 0, &mut flash, &mut psram);
        assert_eq!(usr(&mut s, 0x03, Some(0x1000), &[], 6, &mut flash, &mut psram), [1, 2, 3, 4, 0xff, 0xff]);
        assert_eq!(s.dirty, [(DirtyMem::Flash, 0x1000, 4)]);
        usr(&mut s, 0x06, None, &[], 0, &mut flash, &mut psram);
        usr(&mut s, 0x20, Some(0x1234), &[], 0, &mut flash, &mut psram);
        assert!(flash[0x1000..0x2000].iter().all(|&b| b == 0xff));
    }

    #[test]
    fn the_rom_s_legacy_read_takes_address_and_count_from_one_register() {
        let (mut s, mut flash) = (Spi::new(1), (0..=255u8).cycle().take(0x1000).collect::<Vec<u8>>());
        s.write(0x04, 0x20 | (8 << 24));
        assert!(s.write(0x00, 1 << 31));
        s.execute_memory(&mut flash, &mut []);
        assert_eq!(s.w_bytes(0, 8), [0x20, 0x21, 0x22, 0x23, 0x24, 0x25, 0x26, 0x27]);
        s.write(0x00, 1 << 28);
        s.execute_memory(&mut flash, &mut []);
        assert_eq!(s.read(0x80) & 0xff_ffff, 0x18_40ef);
    }

    #[test]
    fn chip_select_1_reaches_the_psram() {
        let (mut s, mut flash, mut psram) = (Spi::new(1), vec![0xffu8; 16], vec![0u8; 0x80_0000]);
        s.write(0x34, 0x05);                                // CS0 and CS2 disabled, CS1 active
        let id = usr(&mut s, 0x9f, Some(0), &[], 3, &mut flash, &mut psram);
        assert_eq!((id[0], id[1], id[2] >> 5), (0x0d, 0x5d, 2), "64 Mbit");
        usr(&mut s, 0x02, Some(0x12_3456), &[0xaa, 0x55], 0, &mut flash, &mut psram);
        assert_eq!(&psram[0x12_3456..0x12_3458], [0xaa, 0x55]);
        assert_eq!(usr(&mut s, 0x03, Some(0x12_3456), &[], 2, &mut flash, &mut psram), [0xaa, 0x55]);
    }

    #[test]
    fn a_general_purpose_transaction_decodes_into_its_phases() {
        let mut s = Spi::new(3);
        s.write(0x24, (7 << 28) | 0x2e);                    // 8-bit command
        s.write(0x20, (15 << 26) | 7);                      // 16 address bits, 8 dummy clocks
        s.write(0x04, 0xabcd_0000);
        s.write(0x2c, 23);
        s.write(0x1c, USER_COMMAND | USER_ADDR | USER_DUMMY | USER_MISO);
        assert!(s.write(0x00, CMD_USR));
        let t = s.take_transfer().unwrap();
        assert_eq!((t.pre.as_slice(), t.pre_bits, t.dummy_bits, t.tx_bits, t.rx_bits, t.full_duplex), (&[0x2e, 0xab, 0xcd][..], 24, 8, 0, 24, false));
        assert_eq!(t.cs, [true, false, false]);
        s.write(0x38, SLAVE_TRANS_INTEN);
        s.finish_transfer(&t, &[1, 2, 3]);
        assert_eq!(s.read(0x80), 0x0003_0201);
        assert!(s.irq() && s.read(0x00) == 0);
        // data out through the W registers, and through DMA once the link is started
        s.write(0x1c, USER_MOSI | USER_DOUTDIN | USER_MISO);
        s.write(0x28, 15); s.write(0x2c, 15); s.write(0x80, 0x0000_beef);
        s.write(0x00, CMD_USR);
        let t = s.take_transfer().unwrap();
        assert_eq!((t.tx.as_slice(), t.tx_bits, t.full_duplex, t.tx_dma), (&[0xef, 0xbe][..], 16, true, None));
        s.finish_transfer(&t, &[0, 0]);
        s.write(0x104, LINK_START | 0xb_1234);
        s.write(0x00, CMD_USR);
        let t = s.take_transfer().unwrap();
        assert_eq!(t.tx_dma, Some(0x3FFB_1234));
        s.finish_transfer(&t, &[]);
        s.write(0x00, CMD_USR);
        assert_eq!(s.take_transfer().unwrap().tx_dma, None, "the link is consumed: the next transaction reads the W registers");
    }
}
