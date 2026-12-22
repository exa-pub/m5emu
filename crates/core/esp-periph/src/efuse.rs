//! eFuse controller of the ESP32-S3 and its RISC-V siblings (`soc/efuse_reg.h`: the same layout on
//! the S3, C3, C6 and C5). The fuses are modelled as what the read registers show: BLOCK0 is
//! RD_WR_DIS (0x2C) and RD_REPEAT_DATA0..4 (0x30..0x40), BLOCK1 the six words from 0x44, BLOCK2 and
//! BLOCK3 eight words from 0x5C and 0x7C, BLOCK4..10 eight words each from 0x9C.
//!
//! Programming (TRM "eFuse Controller", programming process): firmware writes the bits to burn
//! into PGM_DATA0..7 (0x00..0x1C), the opcode 0x5A5A into CONF (0x1CC), and PGM_CMD (bit 1) with
//! the block number (bits 2..5) into CMD (0x1D4); a fuse can only go from 0 to 1, so the block's
//! words become the OR of what they were and PGM_DATA. A READ_CMD (bit 0) then refreshes the read
//! registers, which here always show the array. Both commands finish at once (CMD reads 0). The
//! Reed-Solomon check words of BLOCK1..10 (PGM_CHECK_VALUE, 0x20..0x28) are not modelled.
use crate::device::{Device, WriteEffect};
use crate::regram::RegRam;

/// The read registers of each block's words, BLOCK0 first (its WR_DIS word, then its five data
/// words), as the PGM_DATA words map onto them.
fn block_words(blk: u32) -> &'static [u32] {
    const B0: [u32; 6] = [0x2c, 0x30, 0x34, 0x38, 0x3c, 0x40];
    const B1: [u32; 6] = [0x44, 0x48, 0x4c, 0x50, 0x54, 0x58];
    const B2: [u32; 8] = [0x5c, 0x60, 0x64, 0x68, 0x6c, 0x70, 0x74, 0x78];
    const B3: [u32; 8] = [0x7c, 0x80, 0x84, 0x88, 0x8c, 0x90, 0x94, 0x98];
    const KEYS: [[u32; 8]; 7] = {
        let mut k = [[0; 8]; 7];
        let mut b = 0;
        while b < 7 { let mut w = 0; while w < 8 { k[b][w] = 0x9c + (b as u32) * 0x20 + (w as u32) * 4; w += 1; } b += 1; }
        k
    };
    match blk { 0 => &B0, 1 => &B1, 2 => &B2, 3 => &B3, 4..=10 => &KEYS[(blk - 4) as usize], _ => &[] }
}

#[derive(emu_snap::Snap)]
pub struct Efuse {
    pub ram: RegRam,
    /// CMD; STATUS is the word before it
    cmd: u32,
}
impl Efuse {
    pub fn new(mac: [u8; 6]) -> Self {
        let mut e = Efuse { ram: RegRam::new(), cmd: 0x1d4 };
        e.ram.write(0x44, u32::from_be_bytes([mac[2], mac[3], mac[4], mac[5]]));
        e.ram.write(0x48, ((mac[0] as u32) << 8 | mac[1] as u32) | (2 << 18));   // wafer_version_minor_lo = 2 (rev v0.2)
        e.ram.write(0x6c, 1);                                                    // blk_version_major = 1
        e.ram.write(0x1cc, 0x8c);
        e.ram.write(0x1d0, 1);                                                   // STATUS.STATE: idle (`pmu_sleep_finish` waits for it)
        e
    }
    /// The C5's and S31's CMD is one word later (0x1D8).
    pub fn with_cmd(mut self, cmd: u32) -> Self { self.ram.write(self.cmd - 4, 0); self.cmd = cmd; self.ram.write(cmd - 4, 1); self.ram.write(cmd, 0); self }
    pub fn read(&self, off: u32) -> u32 { self.ram.read(off) }
    pub fn write(&mut self, off: u32, v: u32) {
        match off {
            o if o == self.cmd => if v & 2 != 0 && self.ram.read(0x1cc) & 0xffff == 0x5a5a { self.program((v >> 2) & 0xf) },   // CMD: done at once
            _ => self.ram.fallback_write(off, v),
        }
    }
    /// PGM_CMD: OR PGM_DATA into the block's fuses.
    fn program(&mut self, blk: u32) {
        for (i, &reg) in block_words(blk).iter().enumerate() {
            let bits = self.ram.read(i as u32 * 4);
            self.ram.write(reg, self.ram.read(reg) | bits);
        }
    }
}

impl Device for Efuse {
    fn read(&mut self, off: u32) -> u32 { Efuse::read(self, off) }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect { Efuse::write(self, off, v); WriteEffect::NONE }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// esp-idf efuse_hal_program then efuse_hal_read, as `esp_efuse_write_field_bit` runs them
    /// for BLOCK0 (the C3's VDD_SPI_AS_GPIO is bit 26 of RD_REPEAT_DATA0, PGM_DATA1).
    #[test]
    fn programming_ors_pgm_data_into_the_block_and_reads_back() {
        let mut e = Efuse::new([0; 6]);
        let before = e.read(0x30);
        e.write(0x04, 1 << 26);                 // PGM_DATA1
        e.write(0x1cc, 0x5a5a);                  // CONF: program opcode
        e.write(0x1d4, 0 << 2 | 2);              // CMD: PGM_CMD, BLOCK0
        e.write(0x1cc, 0x5aa5);                  // CONF: read opcode
        e.write(0x1d4, 1);                       // CMD: READ_CMD
        assert_eq!(e.read(0x1d4), 0, "the command is done");
        assert_eq!(e.read(0x30), before | 1 << 26);
        // a fuse never goes back to 0, and without the program opcode nothing burns
        e.write(0x04, 0);
        e.write(0x1d4, 2);
        assert_eq!(e.read(0x30), before | 1 << 26);
        e.write(0x44 - 0x44, 0xff);             // PGM_DATA0 for BLOCK1 (MAC)
        e.write(0x1cc, 0x5a5a);
        e.write(0x1d4, 1 << 2 | 2);
        assert_eq!(e.read(0x44) & 0xff, 0xff);
    }
}
