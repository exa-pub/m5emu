//! A WCH CH32V003 running Waveshare's I/O-expander firmware (I2C 0x24), as its ESP-IDF driver
//! `custom_io_expander_ch32v003` reaches it (pinned in the README): one-byte registers written as
//! `register, value` and read as `register` then the answer —
//!
//! - 02h direction (1 = output; the driver's reset writes FFh), 03h output levels (reset 00h),
//!   04h input levels (one byte), 05h PWM duty 0..255 (the boards' backlight), 06h ADC (two bytes,
//!   low first, 0..1023), 07h an interrupt byte (`custom_io_expander_get_int`, read as one byte)
//!   ([custom_io_expander_ch32v003.c L20-L32, L98-L190]).
//!
//! The model is of the firmware's register map, not of the MCU. Guesses: what the pins read while
//! they are outputs (their output level); a pin left as an input with nothing driving it reads
//! high (a pull-up); the ADC reads `adc` (set by the board, 0 by default) and the interrupt
//! byte 0; the PWM duty at power-on is 0.
//!
//! [custom_io_expander_ch32v003.c L20-L32, L98-L190]: https://github.com/waveshareteam/Waveshare-ESP32-components/blob/c98841fb730c1b9e50f86391d149c872541d0919/sensor/custom_io_expander_ch32v003/custom_io_expander_ch32v003.c#L20-L32
use super::IoExpander;
use crate::RegPtr;
use esp_periph::i2c::I2cDevice;

pub const ADDRESS: u8 = 0x24;

#[derive(emu_snap::Snap)]
pub struct Ch32v003 {
    /// 1 = output
    pub direction: u8,
    pub output: u8,
    /// PWM duty, 0..255
    pub pwm: u8,
    /// what the ADC reads, 0..1023
    pub adc: u16,
    /// what the board drives on each pin; `None` leaves it to the pull-up
    pub external: [Option<bool>; 8],
    p: RegPtr,
    /// the second byte of a two-byte register being read
    hi: Option<u8>,
    /// data bytes written since the start condition
    data: u8,
    pub writes: u64,
}
impl Default for Ch32v003 { fn default() -> Self { Self::new() } }
impl Ch32v003 {
    pub fn new() -> Self { Ch32v003 { direction: 0, output: 0, pwm: 0, adc: 0, external: [None; 8], p: RegPtr::default(), hi: None, data: 0, writes: 0 } }
    /// The pins' levels: outputs read what they drive, inputs what the board puts on them.
    pub fn levels(&self) -> u8 {
        (0..8).fold(0u8, |v, n| {
            let bit = 1u8 << n;
            let level = if self.direction & bit != 0 { self.output & bit != 0 } else { self.external[n].unwrap_or(true) };
            v | if level { bit } else { 0 }
        })
    }
    /// The PWM output, 0..1.
    pub fn duty(&self) -> f64 { self.pwm as f64 / 255.0 }
    fn set_reg(&mut self, r: u8, v: u8) {
        self.writes += 1;
        match r { 0x02 => self.direction = v, 0x03 => self.output = v, 0x05 => self.pwm = v, _ => {} }
    }
}
impl IoExpander for Ch32v003 {
    fn pins(&self) -> u8 { 8 }
    fn output(&self, n: u8) -> Option<bool> { (n < 8 && self.direction & (1 << n) != 0).then_some(self.output & (1 << n) != 0) }
    fn set_input(&mut self, n: u8, level: bool) { if n < 8 { self.external[n as usize] = Some(level); } }
    fn int_low(&self) -> bool { false }
    /// `pwm`: the PWM output's duty (the boards' backlight).
    fn out(&self, name: &str) -> Option<crate::power::Out> { (name == "pwm").then(|| crate::power::Out::Duty(self.duty())) }
    fn out_names(&self) -> &'static [&'static str] { &["pwm"] }
}
impl I2cDevice for Ch32v003 {
    fn start(&mut self, read: bool) -> bool { self.p.start(read); self.hi = None; self.data = 0; true }
    /// A register byte, then (for a write) its value; the firmware does not step the pointer. A
    /// second value byte is the register's high byte — pins 8..15, which this part has not: the
    /// ESP32-S3-Touch-LCD-7C's factory image writes direction and output as two bytes, low first
    /// (`02 FF FF`, `03 1E 00` in its I2C traffic; an unpublished driver version, the published
    /// 2.0.0 writes one). A guess that the firmware takes it so rather than as the low byte again.
    fn write(&mut self, b: u8) -> bool {
        if let Some(r) = self.p.write(b) {
            self.data += 1;
            if self.data == 1 || !matches!(r, 0x02 | 0x03) { self.set_reg(r, b); }
        }
        true
    }
    fn read(&mut self) -> u8 {
        if let Some(h) = self.hi.take() { return h; }
        match self.p.ptr {
            0x02 => self.direction,
            0x03 => self.output,
            0x04 => self.levels(),
            0x05 => self.pwm,
            0x06 => { let v = self.adc.min(1023); self.hi = Some((v >> 8) as u8); v as u8 }
            _ => 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn write(c: &mut Ch32v003, bytes: &[u8]) { c.start(false); for &b in bytes { c.write(b); } c.stop(); }
    fn read(c: &mut Ch32v003, reg: u8, n: usize) -> Vec<u8> { write(c, &[reg]); c.start(true); let v = (0..n).map(|_| c.read()).collect(); c.stop(); v }

    #[test]
    fn the_drivers_reset_then_pins_and_backlight() {
        let mut c = Ch32v003::new();
        // reset(): direction FFh, output 00h; then xiaozhi's C6-Touch-LCD-2.8 sets three pins high
        write(&mut c, &[0x02, 0xff]);
        write(&mut c, &[0x03, 0x00]);
        assert_eq!(c.output(1), Some(false));
        write(&mut c, &[0x03, 0b1011]);
        assert_eq!((c.output(0), c.output(1), c.output(2), c.output(3)), (Some(true), Some(true), Some(false), Some(true)));
        write(&mut c, &[0x05, 0x80]);
        assert!((c.duty() - 0.502).abs() < 0.01);
        // an input pin reads what the board drives
        write(&mut c, &[0x02, 0x0f]);
        c.set_input(4, false);
        assert_eq!(read(&mut c, 0x04, 1)[0], 0b1110_1011);
        c.adc = 0x2a5;
        assert_eq!(read(&mut c, 0x06, 2), vec![0xa5, 0x02]);
    }

    #[test]
    fn a_second_value_byte_is_the_high_byte() {
        // the ESP32-S3-Touch-LCD-7C's factory image: direction FFFFh, then outputs 001Eh
        let mut c = Ch32v003::new();
        write(&mut c, &[0x02, 0xff, 0xff]);
        write(&mut c, &[0x03, 0x1e, 0x00]);
        assert_eq!((c.output(0), c.output(1), c.output(4)), (Some(false), Some(true), Some(true)));
    }
}
