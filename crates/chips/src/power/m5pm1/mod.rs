//! Stub of the M5PM1, M5Stack's power-management MCU (I2C 0x6E): what drivers need to start and
//! what boards hang on it — the register file, the power configuration, its five GPIOs, the
//! battery and input voltages. The power key, sleep, the watchdog, PWM and interrupts are
//! registers only.
//!
//! From M5Unified `M5PM1_Class.inl` (pinned in the README): device ID read as four bytes from
//! 0x00 (low byte 0x50 of the ID 0x2050, M5GFX `parts/m5pm1.json`); PWR_SRC 0x04 (bits 2:0), WAKE_SRC
//! 0x05 (cleared by writing the complement of a mask), PWR_CFG 0x06 (charge, DCDC, LDO, boost,
//! LED enable in bits 0-4), I2C_CFG 0x09, WDT_CNT 0x0A, SYS_CMD 0x0C; GPIO_MODE 0x10 (1 = output),
//! GPIO_OUT 0x11, GPIO_IN 0x12, GPIO_DRV 0x13 (1 = open drain), pulls 0x14/0x15, functions
//! 0x16/0x17 (two bits a pin); VBAT 0x22, VIN 0x24, 5VOUT 0x26 (16-bit little-endian mV); PWM
//! 0x30-0x35; IRQ status 0x40-0x42, masks 0x43-0x45.
//!
//! Reset values, access and the registers above 0x45 are the [user manual]'s.
//!
//! Guesses (in the README): the source USB, VBAT 4.1 V, VIN 5.0 V; GPIO_IN reads an output as driven and an input as the board puts
//! it (high when nothing does); an open-drain output driven high is released; registers
//! auto-increment.
//!
//! [user manual]: https://m5stack-doc.oss-cn-shenzhen.aliyuncs.com/1207/M5PM1_Datasheet_EN.pdf
use crate::RegPtr;
use crate::io_expander::IoExpander;
use esp_periph::i2c::I2cDevice;

pub const ADDRESS: u8 = 0x6e;
const GPIO_MODE: u8 = 0x10;
const GPIO_OUT: u8 = 0x11;
const GPIO_IN: u8 = 0x12;
const GPIO_DRV: u8 = 0x13;

#[derive(emu_snap::Snap)]
pub struct M5pm1 {
    pub regs: [u8; 0x100],
    p: RegPtr,
    /// the levels the board puts on the GPIOs
    inputs: u8,
}

impl Default for M5pm1 { fn default() -> Self { Self::new() } }

impl M5pm1 {
    pub fn new() -> Self {
        let mut m = M5pm1 { regs: [0; 0x100], p: RegPtr::default(), inputs: 0x1f };
        m.regs[0x00] = 0x50; m.regs[0x01] = 0x20;                    // device ID 0x2050
        m.regs[0x04] = 0x01;                                          // powered from USB (guess)
        // the user manual's register table: hardware and firmware revision; charge, DCDC, LDO and
        // LED control on; low-battery threshold 2.5 V; the GPIOs' outputs open drain; PWM 500 Hz;
        // button times
        for (r, v) in [(0x02, 0x05), (0x03, 0x06), (0x06, 0x17), (0x08, 0x40), (0x13, 0x1f), (0x34, 0xf4), (0x35, 0x01), (0x49, 0x2a)] { m.regs[r] = v; }
        m.set_mv(0x22, 4100); m.set_mv(0x24, 5000);
        m
    }
    fn set_mv(&mut self, reg: u8, mv: u16) { self.regs[reg as usize..reg as usize + 2].copy_from_slice(&mv.to_le_bytes()); }
    /// The battery voltage the chip measures, mV.
    pub fn set_vbat_mv(&mut self, mv: u16) { self.set_mv(0x22, mv); }
    fn gpio_in(&self) -> u8 {
        let (mode, out, od) = (self.regs[GPIO_MODE as usize], self.regs[GPIO_OUT as usize], self.regs[GPIO_DRV as usize]);
        (0..5).fold(0u8, |acc, n| {
            let bit = 1 << n;
            let level = match self.output(n) { Some(l) if !(mode & bit != 0 && od & bit != 0 && out & bit != 0) => l, _ => self.inputs & bit != 0 };
            acc | (level as u8) << n
        })
    }
    fn reg(&self, r: u8) -> u8 {
        match r { GPIO_IN => self.gpio_in(), _ => self.regs.get(r as usize).copied().unwrap_or(0) }
    }
    fn set_reg(&mut self, r: u8, v: u8) {
        match r {
            0x00..=0x04 | GPIO_IN | 0x20..=0x29 | 0x48 => {}         // read only
            0x05 => self.regs[0x05] &= v,                             // the bits written 0 are cleared
            _ => if let Some(x) = self.regs.get_mut(r as usize) { *x = v },
        }
    }
}

impl IoExpander for M5pm1 {
    fn pins(&self) -> u8 { 5 }
    /// GPIO `n` (0..4): driven while it is an output; an open-drain output driven high releases.
    fn output(&self, n: u8) -> Option<bool> {
        if n > 4 { return None; }
        let bit = 1 << n;
        if self.regs[GPIO_MODE as usize] & bit == 0 { return None; }
        let high = self.regs[GPIO_OUT as usize] & bit != 0;
        if high && self.regs[GPIO_DRV as usize] & bit != 0 { Some(true) } else { Some(high) }
    }
    fn set_input(&mut self, n: u8, level: bool) { if n < 5 { if level { self.inputs |= 1 << n } else { self.inputs &= !(1 << n) } } }
    fn int_low(&self) -> bool { false }
}

impl I2cDevice for M5pm1 {
    fn start(&mut self, read: bool) -> bool { self.p.start(read); true }
    fn write(&mut self, b: u8) -> bool { if let Some(r) = self.p.write(b) { self.set_reg(r, b); self.p.ptr = self.p.ptr.wrapping_add(1); } true }
    fn read(&mut self) -> u8 { let v = self.reg(self.p.ptr); self.p.ptr = self.p.ptr.wrapping_add(1); v }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wr(m: &mut M5pm1, r: u8, v: u8) { m.start(false); m.write(r); m.write(v); m.stop(); }
    fn rd(m: &mut M5pm1, r: u8, n: usize) -> Vec<u8> { m.start(false); m.write(r); m.start(true); let v = (0..n).map(|_| m.read()).collect(); m.stop(); v }

    /// M5Unified's begin (ID, wake source, I2C idle and watchdog off), then the StickS3 setup of
    /// xiaozhi: G2 and G3 push-pull outputs driven high, G0 an input.
    #[test]
    fn begin_then_gpios() {
        let mut m = M5pm1::new();
        assert_eq!(rd(&mut m, 0x00, 4)[..2], [0x50, 0x20]);
        rd(&mut m, 0x05, 1);
        wr(&mut m, 0x09, 0); wr(&mut m, 0x0a, 0);
        let mode = rd(&mut m, GPIO_MODE, 1)[0]; wr(&mut m, GPIO_MODE, mode | 0b1100);
        let out = rd(&mut m, GPIO_OUT, 1)[0]; wr(&mut m, GPIO_OUT, out | 0b1100);
        assert_eq!((m.output(2), m.output(3), m.output(0)), (Some(true), Some(true), None));
        m.set_input(0, false);
        assert_eq!(rd(&mut m, GPIO_IN, 1)[0] & 0b1101, 0b1100, "G0 low (charging), G2 and G3 as driven");
        assert_eq!(u16::from_le_bytes(rd(&mut m, 0x22, 2).try_into().unwrap()), 4100);
    }
}
