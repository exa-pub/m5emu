//! The master of the internal I2C bus to the analog circuits (the "regi2c" of ESP-IDF, undocumented):
//! one CTRL word per host, `block | reg << 8`, with `data << 16 | 1 << 24` for a write; bit 25 is
//! busy, and a read's answer is in bits 23..16 (`rom_chip_i2c_readReg_org` of the ESP32-S3's mask
//! ROM, 0x4003_54fc, addresses host n at 0x6000_E000 + 4 * n; the PHY's blocks are on host 1).
//!
//! The analog registers keep what is written to them. The calibrations behind them are not
//! computed; each reports that it is done as soon as it is asked, since firmware polls those bits
//! and prints an error when they stay clear. How long they take is not modelled (E1).
use crate::{Device, RegRam, WriteEffect};
use std::collections::HashMap;

/// Status bits the analog circuits raise when a calibration ends, by `block | reg << 8`:
/// - ULP bias (0x61) register 3 bits 0 and 3, `O_DONE_FLAG` and `BG_O_DONE_FLAG` of the bandgap's
///   o-code: [regi2c_lp_bias.h][1], polled for 10 ms by `calibrate_ocode` ([ocode_init.c][2]),
///   which prints "o_code calibration fail" without them;
/// - RF PLL (0x62) register 7 bit 1, the end of its calibration: `wait_rfpll_cal_end` of
///   the PHY library (ESP-IDF v5.5 `libphy.a` of the S3 and C3; mask ROM of the C6 at 0x4000_5984 and
///   of the S31 at 0x2F82_5874) reads (0x62, host 1, 7, 1, 1) every 20 us, 100 times, then
///   prints "pll_cal exceeds 2ms!!!";
/// - RF PLL (0x62) register 14 bit 7, the end of its charge pump's calibration: `rfpll_chgp_cal`
///   (the C6's `libphy.a`, the S31's mask ROM at 0x2F82_5CD4) reads (0x62, host 1, 14, 7, 7) the
///   same way, then prints "chgp_cal no done!!!". Its result, bits 4..0, reads 0 (a guess);
/// - the P4's audio PLL (0x6F) register 3 bit 7, `OR_CAL_END` ([regi2c_apll.h][3]):
///   `rtc_clk_apll_coeff_set` ([rtc_clk.c][4]) polls it without a limit.
///
/// [1]: https://github.com/espressif/esp-idf/blob/v5.5/components/soc/esp32c6/include/soc/regi2c_lp_bias.h#L37-L43
/// [2]: https://github.com/espressif/esp-idf/blob/v5.5/components/esp_hw_support/port/esp32c6/ocode_init.c#L64-L75
/// [3]: https://github.com/espressif/esp-idf/blob/v5.5/components/soc/esp32p4/include/soc/regi2c_apll.h
/// [4]: https://github.com/espressif/esp-idf/blob/v5.5/components/esp_hw_support/port/esp32p4/rtc_clk.c#L550-L564
pub fn done_bits(key: u32) -> u8 {
    match key & 0xffff {
        0x0361 => 1 << 0 | 1 << 3,
        0x0762 => 1 << 1,
        0x0e62 => 1 << 7,
        0x036f => 1 << 7,
        _ => 0,
    }
}

/// The output of the P4's and S31's audio PLL: crystal x (4 + sdm2 + sdm1 / 256 + sdm0 / 65536) /
/// ((o_div + 2) x 2), `sdm` being sdm2 << 16 | sdm1 << 8 | sdm0 (`rtc_clk_apll_coeff_calc`).
pub fn apll_hz(xtal: u64, o_div: u32, sdm: u32) -> u64 { (xtal * ((4 << 16) + sdm as u64) / ((o_div as u64 + 2) * 2)) >> 16 }

/// The analog registers behind the bus, by `block | reg << 8`.
#[derive(Default, emu_snap::Snap)]
pub struct AnalogRegs(HashMap<u32, u8>);
impl AnalogRegs {
    /// The value of a register: what was written to it, or `unwritten`, and its status bits.
    pub fn read(&self, key: u32, unwritten: u8) -> u8 { self.0.get(&(key & 0xffff)).copied().unwrap_or(unwritten) | done_bits(key) }
    /// The output of the P4's audio PLL ([`apll_hz`]), None until the firmware has set its
    /// coefficients; whether the PLL is powered is not looked at.
    pub fn apll_hz(&self, xtal: u64) -> Option<u64> {
        let reg = |r: u32| self.0.get(&(0x6f | r << 8)).map(|&v| v as u32);
        let (sdm2, o_div) = (reg(7)? & 0x3f, reg(4)? & 0x1f);
        Some(apll_hz(xtal, o_div, sdm2 << 16 | reg(8).unwrap_or(0) << 8 | reg(9).unwrap_or(0)))
    }
    /// A CTRL word: a write (bit 24) takes effect.
    pub fn request(&mut self, ctrl: u32) { if ctrl & (1 << 24) != 0 { self.0.insert(ctrl & 0xffff, (ctrl >> 16) as u8); } }
    /// What a CTRL word reads back: its request, no longer busy, with the data of a read.
    pub fn answer(&self, ctrl: u32, unwritten: u8) -> u32 {
        let c = ctrl & !(1 << 25);
        if c & (1 << 24) != 0 { c } else { c & !(0xff << 16) | (self.read(c, unwritten) as u32) << 16 }
    }
}

/// The block as the ESP32-S3 and the ESP32-C3 have it (0x6000_E000): the hosts' CTRL words, and
/// from 0x40 the PHY's analog handshakes.
#[derive(Default, emu_snap::Snap)]
pub struct I2cMst { ram: RegRam, regs: AnalogRegs }
impl I2cMst { pub fn new() -> Self { Self::default() } }
impl Device for I2cMst {
    fn read(&mut self, off: u32) -> u32 {
        match off {
            0x0 | 0x4 => self.regs.answer(self.ram.read(off), 0),
            // analog-block handshakes (BBPLL cal, pkdet, txdc/rxdc comparators...): the blob writes a start bit and
            // polls a done bit in 26:24; comparator sign bits 31:30 read as 0 — enough for its search loops to run
            0x40..=0x5c => (self.ram.read(off) & 0x3fff_ffff) | (7 << 24),
            _ => self.ram.fallback_read(off),
        }
    }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect {
        match off {
            0x0 | 0x4 => { self.regs.request(v); self.ram.write(off, v) }
            0x40..=0x5c => self.ram.write(off, v),
            _ => self.ram.fallback_write(off, v),
        }
        WriteEffect::NONE
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// As `rom_i2c_readReg_Mask(block, host, reg, msb, lsb)` of the mask ROM asks.
    fn read_mask(m: &mut I2cMst, block: u32, host: u32, reg: u32, msb: u32, lsb: u32) -> u32 {
        m.write(host * 4, block | reg << 8);
        let v = m.read(host * 4);
        assert_eq!(v & (1 << 25), 0, "busy");
        (v >> 16 & 0xff) >> lsb & ((1 << (msb - lsb + 1)) - 1)
    }

    #[test]
    fn what_the_firmware_polls_comes_up() {
        let mut m = I2cMst::new();
        assert_eq!(read_mask(&mut m, 0x62, 1, 7, 1, 1), 1, "wait_rfpll_cal_end");
        assert_eq!(read_mask(&mut m, 0x62, 1, 14, 7, 7), 1, "rfpll_chgp_cal");
        // calibrate_ocode restarts it by IR_RESETB (register 0 bit 0), then polls both flags
        m.write(0, 0x61 | 1 << 24);
        m.write(0, 0x61 | 1 << 16 | 1 << 24);
        assert_eq!((read_mask(&mut m, 0x61, 0, 3, 0, 0), read_mask(&mut m, 0x61, 0, 3, 3, 3)), (1, 1));
    }

    #[test]
    fn both_hosts_reach_the_registers() {
        let mut m = I2cMst::new();
        for host in 0..2 {
            m.write(host * 4, 0x66 | 5 << 8 | (0x40 + host) << 16 | 1 << 24);
            assert_eq!(read_mask(&mut m, 0x66, host, 5, 7, 0), 0x40 + host);
        }
    }

    #[test]
    fn the_audio_pll_ends_its_calibration_and_has_the_rate_of_its_coefficients() {
        let mut r = AnalogRegs::default();
        assert_eq!((r.read(0x036f, 0) >> 7, r.apll_hz(40_000_000)), (1, None));
        // 40 MHz x (4 + 5 + 0x80 / 256) / ((3 + 2) x 2)
        for (reg, v) in [(7, 5), (8, 0x80), (9, 0), (4, 3)] { r.request(0x6f | reg << 8 | v << 16 | 1 << 24); }
        assert_eq!(r.apll_hz(40_000_000), Some(38_000_000));
    }
}
