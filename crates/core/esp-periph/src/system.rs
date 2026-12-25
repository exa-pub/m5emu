use crate::device::{Device, WriteEffect};
use crate::regram::RegRam;

// ------------------------------------------------------------------ SYSTEM
/// SYSTEM registers, including the `SYSTEM_CPU_INTR_FROM_CPU_0..3` software-interrupt latches
/// (at `sw_int_off`: 0x30 on the S3, 0x28 on the C3), which are interrupt sources, and
/// SYSCLK_CONF (at `sysclk_off`: 0x60 and 0x58).
#[derive(emu_snap::Snap)]
pub struct SystemRegs { pub ram: RegRam, pub sw_int: u32, sw_int_off: u32, sysclk_off: u32 }
/// SYSCLK_CONF's read-only bits: CLK_XTAL_FREQ (bits 18:12), the crystal's 40 MHz, which the ROM's
/// `ets_get_xtal_freq` returns, and CLK_DIV_EN (bit 19), as read on an S3; the C3 is taken for the
/// same (ESP32-S3 TRM v1.8 register 17.20, ESP32-C3 TRM register 16.10).
const SYSCLK_FIXED: u32 = 1 << 19 | 40 << 12;
const SYSCLK_RW: u32 = 0xfff;            // SOC_CLK_SEL, PRE_DIV_CNT
impl SystemRegs {
    /// values the 2nd-stage bootloader leaves behind; used by the HLE app-boot shortcut
    pub fn preset_after_bootloader(&mut self) { self.ram.write(0x10, (1 << 2) | 2); self.ram.write(self.sysclk_off, 1 << 10); }
    pub fn new(sw_int_off: u32, sysclk_off: u32) -> Self {
        let mut s = SystemRegs { ram: RegRam::new(), sw_int: 0, sw_int_off, sysclk_off };
        s.ram.write(sysclk_off, 1);            // the crystal, PRE_DIV_CNT 1
        s.ram.write(0x18, 0xffff_ffff); s.ram.write(0x1c, 0xffff_ffff);
        s
    }
    fn sw_bit(&self, off: u32) -> Option<u32> { if (self.sw_int_off..self.sw_int_off + 16).contains(&off) { Some((off - self.sw_int_off) / 4) } else { None } }
    pub fn read(&self, off: u32) -> u32 {
        if let Some(b) = self.sw_bit(off) { return (self.sw_int >> b) & 1; }
        match off {
            0xffc => 0x2101220,
            _ if off == self.sysclk_off => self.ram.read(off) & SYSCLK_RW | SYSCLK_FIXED,
            _ => self.ram.fallback_read(off),
        }
    }
    pub fn write(&mut self, off: u32, v: u32) {
        if let Some(b) = self.sw_bit(off) { if v & 1 != 0 { self.sw_int |= 1 << b } else { self.sw_int &= !(1 << b) } self.ram.write(off, v); } else { self.ram.fallback_write(off, v); }
    }
}

impl Device for SystemRegs {
    fn read(&mut self, off: u32) -> u32 { SystemRegs::read(self, off) }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect { SystemRegs::write(self, off, v); WriteEffect::NONE }
    fn irq_sources(&self) -> u64 { (self.sw_int & 0xf) as u64 }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// What esptool's stub sets its UART's baud from: the ROM wrote only the clock's selection.
    #[test]
    fn the_crystal_s_frequency_is_read_only() {
        let mut s = SystemRegs::new(0x30, 0x60);
        assert_eq!(s.read(0x60), 0x000a_8001);
        s.write(0x60, !0 << 20 | 1 << 10);
        assert_eq!(s.read(0x60), 0x000a_8400);
        let c3 = SystemRegs::new(0x28, 0x58);
        assert_eq!((c3.read(0x58) >> 12 & 0x7f, c3.read(0x60)), (40, 0));
    }
}
