use crate::device::{Device, WriteEffect};
use crate::regram::RegRam;

/// Which array a SPI command wrote (the SoC maps this to its own buffer ids).
#[derive(Clone, Copy, PartialEq, Eq, Debug, emu_snap::Snap)]
pub enum DirtyMem { Flash, Psram }

/// The PSRAM die on CS1 and the line mode it answers in. A quad part (ESP-PSRAM / APS6404,
/// "R2" packages) answers the SPI read-ID command 9Fh and not the OPI mode-register read; an
/// octal part (APS6408, "R8"/"R8V"/"R16V") answers only the latter. Each driver of ESP-IDF
/// probes its own kind (`esp_psram_impl_ap_quad.c` `psram_read_id`, `esp_psram_impl_octal.c`
/// `s_get_psram_mode_reg`) and gives up on garbage ("PSRAM ID read error … or wrong PSRAM line
/// mode"). `Any` answers both, for a board whose description does not say which part it has.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, emu_snap::Snap)]
pub enum PsramMode { #[default] Any, Quad, Octal }

/// The mode registers MR0..MR8 of an AP Memory part at power-on, as the drivers print them on real
/// boards; the read path puts the size into MR2 (bits 2:0).
///
/// The S3's 8 MB 3.3 V octal part (ESP32-S3R8): generation 3, 3 V, fast refresh, hybrid wrap 32
/// ([one of 104 alike logs](https://github.com/waveshareteam/ESP32-S3-Touch-LCD-4/issues/12)).
pub const MR_OCTAL_3V: [u8; 9] = [0x09, 0x0d, 0x90, 0x60, 0x20, 0, 0, 0, 0x05];
/// The S3's 16 MB 1.8 V octal part (ESP32-S3R16V): generation 4
/// ([log](https://github.com/espressif/esp-brookesia/issues/47)).
pub const MR_OCTAL_1V8: [u8; 9] = [0x09, 0x0d, 0x98, 0x20, 0x20, 0, 0, 0, 0x05];
/// The P4's 16-line part: generation 4, good die 6, SRF 2
/// ([one of 65 alike logs](https://github.com/espressif/esp-iot-solution/issues/741)).
pub const MR_HEX: [u8; 9] = [0x09, 0x0d, 0xd8, 0x20, 0x20, 0, 0, 0, 0x03];
/// The S31's octal part: another vendor (0x1a), generation 1, good die 6, SRF 2
/// ([log](https://github.com/espressif/esp-claw/issues/110)).
pub const MR_S31: [u8; 9] = [0x09, 0x1a, 0xc0, 0x20, 0x20, 0, 0, 0, 0x03];

// ------------------------------------------------------------------ SPI flash controller (SPI_MEM: SPI1 = command engine, SPI0 = cache path)
#[derive(emu_snap::Snap)]
pub struct SpiMem {
    /// Whether a PSRAM device sits on CS1. True for the S3; the C3 has no PSRAM, and without
    /// this a flash command issued with CS0 disabled is misrouted to the PSRAM branch and
    /// answered with zeros (found on real C3 silicon: `E memspi: no response`).
    pub has_psram: bool,
    pub regs: RegRam,
    /// (memory, offset, len) ranges the last command wrote, for the bus's page versions
    pub dirty: Vec<(DirtyMem, usize, usize)>,
    pub w: [u32; 16],
    pub pending_cmd: u32,
    pub status: u32,
    pub jedec: [u8; 3],
    pub is_spi1: bool,
    pub log: bool,
    /// octal PSRAM (APS6408-like) mode registers MR0..MR8, device on CS1 (SPI1 only)
    pub psram_mr: [u8; 9],
    /// which commands the PSRAM die answers
    pub psram_mode: PsramMode,
    /// An octal (MXIC OPI) flash's configuration register 2 at address 0: bits 1..0 are 00 for
    /// SPI, 01 for STR OPI, 10 for DTR OPI (written with WRCR2, 72h, which ESP-IDF's
    /// `s_set_flash_dtr_str_opi_mode` sends, IDF v5.5.2 spi_flash/esp32s3/spi_flash_oct_flash_init.c).
    pub flash_cr2: u8,
    /// whether the die's data is sampled outside its eye, for the flash and for the PSRAM: the SoC
    /// says so before a command, from its timing registers (`mspi_eye`). A read then gets the beat
    /// before each one (a guess: the pass or fail is what the driver looks at).
    pub missed: [bool; 2],
}
impl SpiMem {
    pub fn new(is_spi1: bool) -> Self { SpiMem { has_psram: true, regs: RegRam::new(), dirty: Vec::new(), w: [0; 16], pending_cmd: 0, status: 0x200, jedec: [0x20, 0x40, 0x17], is_spi1, log: false , psram_mr: MR_OCTAL_3V, psram_mode: PsramMode::Any, flash_cr2: 0, missed: [false; 2] } }
    pub fn read(&self, off: u32) -> u32 {
        match off {
            0x0 => 0,                                   // CMD: always idle after execution
            0x2c => self.status,                        // RD_STATUS
            0x54 => 0,                                  // FSM idle
            0x58..=0x94 => self.w[((off - 0x58) / 4) as usize],
            0xa4 => 0,                                  // SUS_STATUS
            0x3fc => 0x2101040,
            _ => self.regs.fallback_read(off),
        }
    }
    /// Returns true if a command must be executed against the flash array.
    pub fn write(&mut self, off: u32, v: u32) -> bool {
        match off {
            0x0 => { self.pending_cmd = v; return v & 0xffff_0003 != 0; }
            0x2c => {}   // RD_STATUS is written by hardware only
            0x58..=0x94 => self.w[((off - 0x58) / 4) as usize] = v,
            _ => self.regs.fallback_write(off, v),
        }
        false
    }
    fn w_bytes(&self, n: usize) -> Vec<u8> { let mut o = Vec::with_capacity(n); for i in 0..n { o.push((self.w[(i / 4) & 15] >> ((i % 4) * 8)) as u8); } o }
    fn set_w_bytes(&mut self, data: &[u8]) { for w in self.w.iter_mut() { *w = 0; } for (i, b) in data.iter().enumerate().take(64) { self.w[i / 4] |= (*b as u32) << ((i % 4) * 8); } }

    /// The dummy clocks of a quad flash read beyond those its command needs (ESP-IDF's
    /// `SPI1_R_QIO_DUMMY_CYCLELEN`, `_DIO_`, `_FAST_` of rom/spi_flash.h, a clock less than sent).
    pub fn flash_extra_dummy(&self) -> i32 {
        let needs = match self.regs.read(0x20) & 0xff { 0xeb => 5, 0xbb => 3, _ => 7 };
        (self.regs.read(0x1c) & 0x3f) as i32 - needs
    }
    /// What the controller samples of a die's data: the data, or the beat before each one.
    fn sampled(&self, die: DirtyMem, mut data: Vec<u8>) -> Vec<u8> {
        if self.missed[die as usize] { data.insert(0, 0xff); data.pop(); }
        data
    }

    pub fn execute(&mut self, flash: &mut [u8], psram: &mut [u8]) {
        let cmd = self.pending_cmd; self.pending_cmd = 0;
        let user = self.regs.read(0x18); let user1 = self.regs.read(0x1c); let user2 = self.regs.read(0x20);
        let addr_reg = self.regs.read(0x4);
        let miso_bytes = ((self.regs.read(0x28) & 0x3ff) as usize + 8) / 8;
        let mosi_bytes = ((self.regs.read(0x24) & 0x3ff) as usize + 8) / 8;
        let addr_bits = ((user1 >> 26) & 0x3f) + 1;
        let addr = if addr_bits > 24 { addr_reg } else { addr_reg & 0xff_ffff };
        let fsize = flash.len();
        let rd = |a: u32, n: usize| -> Vec<u8> { (0..n).map(|i| { let x = a as usize + i; if x < fsize { flash[x] } else { 0xff } }).collect() };
        // IDF v5.5.5 components/soc/esp32s3/register/soc/spi_mem_reg.h:
        // USR bit 18 (110-113), MISO/MOSI bits 28/27 (383-391), CS disable (560-570).
        let misc = self.regs.read(0x34);
        if self.has_psram && cmd & (1 << 18) != 0 && misc & 1 != 0 && misc & 2 == 0 {   // USR command with CS0 disabled, CS1 enabled: PSRAM
            let c16 = user2 & 0xffff;
            let has_miso = user & (1 << 28) != 0; let has_mosi = user & (1 << 27) != 0;
            if self.log { eprintln!("[spi1] psram cmd {:#06x} addr {:#x} miso {} mosi {}", c16, addr, if has_miso { miso_bytes } else { 0 }, if has_mosi { mosi_bytes } else { 0 }); }
            let psize = psram.len();
            if psize == 0 {
                if has_miso { self.set_w_bytes(&vec![0xff; miso_bytes]); }
                return;
            }
            // IDF v5.5.5 components/esp_psram/device/esp_quad_psram_defs_ap.h:21-60;
            // v4.4.8 components/esp_hw_support/port/esp32s3/spiram_psram.c:46-83
            // use the same commands, KGD and 2/4/8 MiB density encoding.
            // Revision bits and absent-device 0xff are inferred model choices.
            // a die of the other kind decodes none of the other mode's commands: its data lines float
            // (read as ones here, a guess), writes are lost, and the driver finds no ID it knows
            let foreign = match c16 {
                0x9f | 0x02 | 0x38 | 0x03 | 0x0b | 0xeb => self.psram_mode == PsramMode::Octal,   // SPI / QPI commands
                0x4040 | 0xC0C0 | 0x8080 | 0x0000 => self.psram_mode == PsramMode::Quad,        // OPI DTR commands
                _ => false,
            };
            if foreign {
                if has_miso { self.set_w_bytes(&vec![0xff; miso_bytes]); }
                return;
            }
            match c16 {
                0x9f => {
                    let density = match psize {
                        0x200000 => 0x02, 0x400000 => 0x22, 0x800000 => 0x42,
                        _ => { self.set_w_bytes(&vec![0xff; miso_bytes]); return; }
                    };
                    self.set_w_bytes(&[0x0d, 0x5d, density][..miso_bytes.min(3)]);
                }
                0x4040 => {   // mode register read
                    // MR2 bits 2:0 are the density of the octal part: 1 = 32, 3 = 64, 5 = 128, 7 = 256 Mbit
                    // (IDF v5.5.5 components/esp_psram/esp32s3/esp_psram_impl_octal.c, `s_print_psram_info`)
                    let density = match psize { 0x400000 => 1, 0x1000000 => 5, 0x2000000 => 7, _ => 3 };
                    let mut mr = self.psram_mr; mr[2] = (mr[2] & !7) | density;
                    let i = (addr & 0xf) as usize; let d: Vec<u8> = (0..miso_bytes).map(|k| *mr.get(i + k).unwrap_or(&0)).collect(); self.set_w_bytes(&d);
                }
                0xC0C0 => { let d = self.w_bytes(mosi_bytes); let i = (addr & 0xf) as usize; for (k, b) in d.iter().enumerate() { if i + k == 0 || i + k == 8 { self.psram_mr[i + k] = *b; } } }   // mode register write (MR0/MR8 writable)
                0x02 | 0x38 | 0x8080 => { let d = self.w_bytes(mosi_bytes); self.dirty.push((DirtyMem::Psram, addr as usize, d.len())); for (k, b) in d.iter().enumerate() { let x = addr as usize + k; if x < psize { psram[x] = *b; } } }   // sync write
                0x03 | 0x0b | 0xeb | 0x0000 => { let d: Vec<u8> = (0..miso_bytes).map(|k| { let x = addr as usize + k; if x < psize { psram[x] } else { 0 } }).collect(); let d = self.sampled(DirtyMem::Psram, d); self.set_w_bytes(&d); }   // sync read
                _ => { if has_miso { self.set_w_bytes(&vec![0u8; miso_bytes]); } }
            }
            return;
        }
        if cmd & (1 << 18) != 0 {   // USR: command from USER2
            let c = if user & (1 << 31) != 0 { (user2 & 0xff) as u8 } else { 0 };
            let has_addr = user & (1 << 30) != 0;
            let has_miso = user & (1 << 28) != 0;
            let has_mosi = user & (1 << 27) != 0;
            if self.log { eprintln!("[spi1] usr cmd {:#04x} addr {:#x}{} miso {} mosi {}", c, addr, if has_addr { "" } else { " (no addr)" }, if has_miso { miso_bytes } else { 0 }, if has_mosi { mosi_bytes } else { 0 }); }
            // In DTR OPI mode the flash sends its registers at the single rate, each byte over a
            // whole clock: the controller, sampling both edges, sees every byte twice (IDF v5.5.2
            // spi_flash_chip_mxic_opi.c `spi_flash_chip_mxic_opi_read_id`). The command's second
            // byte (its inverse, `MXIC_CMD16`) is in USER2's high byte, which the match ignores.
            let regs = |bytes: &[u8]| -> Vec<u8> { if self.flash_cr2 & 3 == 2 { bytes.iter().flat_map(|&b| [b, b]).collect() } else { bytes.to_vec() } };
            match c {
                // with their 32-bit-address forms for chips above 16 MB (ESP-IDF `spi_flash_defs.h`: 13h 0Ch 3Ch 6Ch BCh ECh),
                // and the MXIC octal reads 8READ (ECh) and 8DTRD (EEh)
                0x03 | 0x0b | 0x3b | 0x6b | 0xbb | 0xeb | 0x13 | 0x0c | 0x3c | 0x6c | 0xbc | 0xec | 0xee => { let d = self.sampled(DirtyMem::Flash, rd(addr, miso_bytes)); self.set_w_bytes(&d); }
                0x9f => { let j = regs(&self.jedec); self.set_w_bytes(&j); }
                0x05 => { let s = regs(&[self.status as u8]); self.set_w_bytes(&s); }
                0x35 => { let s = self.status; self.set_w_bytes(&[(s >> 8) as u8]); }
                0x71 => { let v = regs(&[self.flash_cr2]); self.set_w_bytes(&v); }                      // RDCR2
                0x99 => self.flash_cr2 = 0,                                                              // RST: back to SPI
                0x72 => { if self.status & 0x02 != 0 && addr == 0 { self.flash_cr2 = self.w_bytes(1)[0]; } self.status &= !0x02; }   // WRCR2
                0x06 => self.status |= 0x02,                       // WREN: set WEL
                0x04 => self.status &= !0x02,                      // WRDI
                0x01 | 0x31 | 0x11 => self.status &= !0x02,        // WRSR*: latch consumed (keep QE set)
                0x15 => self.set_w_bytes(&[0x00]),
                0x02 | 0x32 | 0x38 | 0x12 => { let d = self.w_bytes(mosi_bytes); for (i, b) in d.iter().enumerate() { let x = addr as usize + i; if x < fsize { flash[x] &= *b; } } self.dirty.push((DirtyMem::Flash, addr as usize, d.len())); self.status &= !0x02; }
                0x20 | 0x21 => { let a = (addr as usize) & !0xfff; for b in flash.iter_mut().take((a + 0x1000).min(fsize)).skip(a) { *b = 0xff; } self.dirty.push((DirtyMem::Flash, a, 0x1000)); self.status &= !0x02; }
                0x52 => { let a = (addr as usize) & !0x7fff; for b in flash.iter_mut().take((a + 0x8000).min(fsize)).skip(a) { *b = 0xff; } self.dirty.push((DirtyMem::Flash, a, 0x8000)); self.status &= !0x02; }
                0xd8 | 0xdc => { let a = (addr as usize) & !0xffff; for b in flash.iter_mut().take((a + 0x10000).min(fsize)).skip(a) { *b = 0xff; } self.dirty.push((DirtyMem::Flash, a, 0x10000)); self.status &= !0x02; }
                0xc7 | 0x60 => { for b in flash.iter_mut() { *b = 0xff; } self.dirty.push((DirtyMem::Flash, 0, fsize)); self.status &= !0x02; }
                _ => { if has_miso { self.set_w_bytes(&vec![0u8; miso_bytes]); } }
            }
            return;
        }
        if cmd & (1 << 31) != 0 { let d = self.sampled(DirtyMem::Flash, rd(addr, miso_bytes)); self.set_w_bytes(&d); }                       // FLASH_READ
        if cmd & (1 << 28) != 0 { let j = self.jedec; self.set_w_bytes(&j); }                                   // RDID
        if cmd & (1 << 30) != 0 { self.status |= 0x02; }                                                         // WREN
        if cmd & (1 << 29) != 0 { self.status &= !0x02; }                                                        // WRDI
        if cmd & (1 << 26) != 0 { self.status &= !0x02; }                                                        // WRSR
        // RDSR (bit 27): RD_STATUS already reflects the live status register
        if cmd & (1 << 25) != 0 {                                                                                // PP
            let n = if addr_reg >> 24 != 0 { (addr_reg >> 24) as usize } else { mosi_bytes };
            let d = self.w_bytes(n);
            for (i, b) in d.iter().enumerate() { let x = (addr & 0xff_ffff) as usize + i; if x < fsize { flash[x] &= *b; } }
            self.dirty.push((DirtyMem::Flash, (addr & 0xff_ffff) as usize, d.len()));
            self.status &= !0x02;
        }
        if cmd & (1 << 24) != 0 { let a = (addr as usize) & !0xfff; for b in flash.iter_mut().take((a + 0x1000).min(fsize)).skip(a) { *b = 0xff; } self.dirty.push((DirtyMem::Flash, a, 0x1000)); self.status &= !0x02; }      // SE
        if cmd & (1 << 23) != 0 { let a = (addr as usize) & !0xffff; for b in flash.iter_mut().take((a + 0x10000).min(fsize)).skip(a) { *b = 0xff; } self.dirty.push((DirtyMem::Flash, a, 0x10000)); }    // BE
        if cmd & (1 << 22) != 0 { for b in flash.iter_mut() { *b = 0xff; } self.dirty.push((DirtyMem::Flash, 0, fsize)); }                          // CE
    }
}

impl Device for SpiMem {
    fn read(&mut self, off: u32) -> u32 { SpiMem::read(self, off) }
    /// Only SPI1 is the command engine; SPI0 is the cache path and its command bit is ignored.
    fn write(&mut self, off: u32, v: u32) -> WriteEffect { if SpiMem::write(self, off, v) && self.is_spi1 { WriteEffect::SPI_EXEC } else { WriteEffect::NONE } }
    fn debug(&mut self, on: bool) { self.log = on; }
}

#[cfg(test)]
mod tests {
    use super::{PsramMode, SpiMem};

    /// The quad read-ID (9Fh) and the octal mode-register read (4040h) of one die.
    fn ids(mode: PsramMode) -> (u32, u32) {
        let mut spi = SpiMem::new(true);
        spi.psram_mode = mode;
        let mut psram = vec![0; 0x200000];
        spi.write(0x18, (1 << 31) | (1 << 28));
        spi.write(0x28, 47);
        spi.write(0x34, 1);
        let mut read = |c| { spi.write(0x20, c); spi.write(0, 1 << 18); spi.execute(&mut [], &mut psram); spi.w[0] & 0xffffff };
        (read(0x9f), read(0x4040))
    }

    #[test]
    fn a_die_answers_only_the_probe_of_its_line_mode() {
        assert_eq!(ids(PsramMode::Quad), (0x025d0d, 0xffffff), "ESP32-S3FH4R2: 2 MB quad, KGD 5Dh");
        let (quad, octal) = ids(PsramMode::Octal);
        assert_eq!((quad, octal & 0x1f00), (0xffffff, 0x0d00), "an octal die: vendor ID 0Dh (AP) in MR1, no read-ID");
        let (quad, octal) = ids(PsramMode::Any);
        assert_eq!((quad, octal & 0x1f00), (0x025d0d, 0x0d00));
    }

    #[test]
    fn cs1_quad_id_tracks_capacity_and_keeps_octal_and_flash_ids() {
        for (size, id) in [(0, 0xffffff), (0x100000, 0xffffff), (0x200000, 0x025d0d), (0x400000, 0x225d0d), (0x800000, 0x425d0d), (0x1000000, 0xffffff)] {
            let mut spi = SpiMem::new(true);
            let mut psram = vec![0; size];
            spi.write(0x18, (1 << 31) | (1 << 28));
            spi.write(0x20, 0x9f);
            spi.write(0x28, 47);
            spi.write(0x34, 1);
            spi.write(0, 1 << 18);
            spi.execute(&mut [], &mut psram);
            assert_eq!(spi.w[0] & 0xffffff, id);
            if size == 0 {
                spi.write(0x20, 0x4040);
                spi.write(0, 1 << 18);
                spi.execute(&mut [], &mut psram);
                assert_eq!(spi.w[0], u32::MAX);
            } else {
                spi.write(0x20, 0x4040);
                spi.write(0, 1 << 18);
                spi.execute(&mut [], &mut psram);
                // MR2's density bits follow the size: 32 Mbit 1, 128 Mbit 5, else 64 Mbit 3
                let density = match size { 0x400000 => 1, 0x1000000 => 5, _ => 3 };
                assert_eq!(spi.w[0] & 0xffffff, 0x900d09 | density << 16);
                for write in [0x02, 0x38, 0x8080] {
                    spi.write(0x24, 31);
                    let value = 0x12340000 | write;
                    spi.write(0x58, value);
                    spi.write(0x20, write);
                    spi.write(0, 1 << 18);
                    spi.execute(&mut [], &mut psram);
                    for read in [0x03, 0x0b, 0xeb, 0x0000] {
                        spi.write(0x58, 0);
                        spi.write(0x20, read);
                        spi.write(0, 1 << 18);
                        spi.execute(&mut [], &mut psram);
                        assert_eq!(spi.w[0], value);
                    }
                }
            }
            spi.write(0x34, 2);
            spi.write(0x20, 0x9f);
            spi.write(0, 1 << 18);
            spi.execute(&mut [], &mut psram);
            assert_eq!(spi.w[0] & 0xffffff, 0x174020);
        }
    }
}
