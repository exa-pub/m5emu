//! XPTEK XPT2046 resistive touch controller (SPI), ADS7846-compatible: a control byte selects
//! a channel, and the 12-bit (or 8-bit) result follows on DOUT.
//!
//! From the reference drivers (pinned in the README):
//! - the control byte: start bit 7, channel A2..A0 in bits 6:4 (1 = Y, 3 = Z1, 4 = Z2, 5 = X,
//!   0/7 temperature, 2 battery, 6 auxiliary), bit 3 8-bit mode, bit 2 single-ended, PD1:PD0
//!   in bits 1:0, where PD0 = 1 keeps the ADC on and the pen interrupt off (linux `ads7846.c`
//!   L167-L194);
//! - the result is read as the next 16 clocks, the 12 bits in bits 14:3 (`>> 3`), and the next
//!   control byte may go out during the last 8 of them (LovyanGFX `Touch_XPT2046.inl`
//!   L68-L96: 0x91 Y, 0xB1 Z1, 0xD1 X, 0xC1 Z2, seven times, then 0x80 to power down with
//!   PENIRQ on); LovyanGFX takes a sample only while PENIRQ is low.
//!
//! The bus side is the pins: `select` follows CS, `clock` takes DIN at a rising SCLK edge and
//! gives the DOUT level the master samples there; `exchange` does whole bytes. The host's
//! panel coordinates become ADC readings through `Calibration`.
//!
//! Guesses (listed in the README): the default calibration (200..3900 on both axes, X on the X
//! channel), the readings with no touch (X and Y 0, Z1 0, Z2 4095), the pressure readings of a
//! touch (Z1 1200, Z2 2400), the temperature (0x300), battery (0x800) and auxiliary (0)
//! readings, and that CS high abandons a conversion.
use super::Fingers;

/// How panel coordinates map to ADC counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, emu_snap::Snap)]
pub struct Calibration { pub x_min: u16, pub x_max: u16, pub y_min: u16, pub y_max: u16, pub swap_xy: bool }
impl Default for Calibration { fn default() -> Self { Calibration { x_min: 200, x_max: 3900, y_min: 200, y_max: 3900, swap_xy: false } } }

#[derive(emu_snap::Snap)]
pub struct Xpt2046 {
    pub width: u16,
    pub height: u16,
    pub cal: Calibration,
    fingers: Fingers<1>,
    selected: bool,
    collecting: bool,
    shift: u8,
    nbits: u8,
    out: u32,
    out_n: u8,
    /// PD0 of the last control byte was 0: the pen interrupt is on
    penirq: bool,
    pub conversions: u64,
}

impl Xpt2046 {
    pub fn new(width: u16, height: u16) -> Self {
        Xpt2046 { width, height, cal: Calibration::default(), fingers: Fingers::default(), selected: false, collecting: false, shift: 0, nbits: 0, out: 0, out_n: 0, penirq: true, conversions: 0 }
    }
    pub fn with_calibration(mut self, cal: Calibration) -> Self { self.cal = cal; self }

    fn scale(v: u16, dim: u16, lo: u16, hi: u16) -> u16 {
        if dim <= 1 { return lo; }
        (lo as i32 + (v.min(dim - 1) as i32) * (hi as i32 - lo as i32) / (dim as i32 - 1)).clamp(0, 4095) as u16
    }
    /// The 12-bit reading of channel `ch`.
    pub fn measure(&self, ch: u8) -> u16 {
        let f = self.fingers.f[0];
        let (px, py) = if self.cal.swap_xy { (f.y, f.x) } else { (f.x, f.y) };
        let (pw, ph) = if self.cal.swap_xy { (self.height, self.width) } else { (self.width, self.height) };
        match (ch, f.down) {
            (5, true) => Self::scale(px, pw, self.cal.x_min, self.cal.x_max),
            (1, true) => Self::scale(py, ph, self.cal.y_min, self.cal.y_max),
            (3, true) => 1200,
            (4, true) => 2400,
            (4, false) => 4095,
            (0 | 7, _) => 0x300,
            (2, _) => 0x800,
            _ => 0,
        }
    }
    fn convert(&mut self, ctrl: u8) {
        self.conversions += 1;
        let v = self.measure((ctrl >> 4) & 7);
        if ctrl & 0x08 != 0 { self.out = (v >> 4) as u32; self.out_n = 9; } else { self.out = v as u32; self.out_n = 13; }
        self.penirq = ctrl & 0x01 == 0;
    }

    /// CS: `true` while it is low.
    pub fn select(&mut self, low: bool) {
        if self.selected && !low { self.collecting = false; self.nbits = 0; self.out_n = 0; }
        self.selected = low;
    }
    /// One clock: `din` is latched, the returned DOUT is what the master samples at this edge.
    pub fn clock(&mut self, din: bool) -> bool {
        if !self.selected { return false; }
        let dout = self.out_n > 0 && (self.out >> (self.out_n - 1)) & 1 != 0;
        self.out_n = self.out_n.saturating_sub(1);
        if self.collecting {
            self.shift = self.shift << 1 | din as u8;
            self.nbits += 1;
            if self.nbits == 8 { self.collecting = false; let c = self.shift; self.convert(c); }
        } else if din {
            self.collecting = true; self.shift = 1; self.nbits = 1;
        }
        dout
    }
    /// Whole bytes, MSB first, as an SPI controller in mode 0 clocks them.
    pub fn exchange(&mut self, tx: &[u8]) -> Vec<u8> {
        tx.iter().map(|&b| (0..8).rev().fold(0u8, |acc, i| acc << 1 | self.clock(b >> i & 1 != 0) as u8)).collect()
    }

    pub fn touch(&mut self, id: usize, x: u16, y: u16, down: bool) { self.fingers.set(id, x, y, down); }
    /// PENIRQ: low while the pen touches and the interrupt is on.
    pub fn int_low(&self) -> bool { self.penirq && self.fingers.any() }
}

/// On an SPI controller's bus: a transfer is clocked while CS is low, the select going high
/// ends it.
impl crate::SpiDevice for Xpt2046 {
    fn transfer(&mut self, tx: &[u8], rx_len: usize, full_duplex: bool) -> Vec<u8> {
        self.select(true);
        let rx = self.exchange(tx);
        if full_duplex { rx } else { self.exchange(&vec![0; rx_len]) }
    }
    fn deselect(&mut self) { self.select(false); }
}

impl crate::TouchPanel for Xpt2046 {
    fn touch(&mut self, id: usize, x: u16, y: u16, down: bool) { Xpt2046::touch(self, id, x, y, down); }
    fn int_low(&self) -> bool { Xpt2046::int_low(self) }
    /// The XPT2046 has no reset pin.
    fn set_reset(&mut self, _asserted: bool) {}
    fn touches(&self) -> Vec<(usize, u16, u16)> { self.fingers.touches() }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// LovyanGFX getTouchRaw L48-L96, literally: 57 bytes, seven rounds of four conversions
    fn lovyangfx(t: &mut Xpt2046) -> Option<(u16, u16, u16)> {
        if !t.int_low() { return None; }
        let mut data = [0u8; 57];
        data[0] = 0x91; data[2] = 0xb1; data[4] = 0xd1; data[6] = 0xc1; data[56] = 0x80;
        for k in 1..7 { for j in 0..8 { data[k * 8 + j] = data[j]; } }
        t.select(true);
        let rx = t.exchange(&data);
        t.select(false);
        let (mut xt, mut yt, mut zt) = (vec![], vec![], vec![]);
        for j in 0..7 {
            let d = &rx[j * 8..];
            let x = ((d[5] as i32) << 8 | d[6] as i32) >> 3;
            let y = ((d[1] as i32) << 8 | d[2] as i32) >> 3;
            let z = 0x3200 + y - x + ((((d[3] as i32) << 8 | d[4] as i32) - ((d[7] as i32) << 8 | d[8] as i32)) >> 1);
            if x > 128 && x <= 3968 { xt.push(x); }
            if y > 128 && y <= 3968 { yt.push(y); }
            if z > 0 { zt.push(z); }
        }
        if xt.len() < 3 || yt.len() < 3 || zt.len() < 3 { return None; }
        xt.sort(); yt.sort(); zt.sort();
        let size = (zt[zt.len() >> 1] >> 8) as u16;
        (size != 0).then(|| (xt[xt.len() >> 1] as u16, yt[yt.len() >> 1] as u16, size))
    }

    #[test]
    fn lovyangfx_reads_a_touch_through_the_overlapped_conversions() {
        let mut t = Xpt2046::new(320, 240);
        assert_eq!(lovyangfx(&mut t), None, "PENIRQ high: no read");
        t.touch(0, 0, 239, true);
        let (x, y, size) = lovyangfx(&mut t).unwrap();
        assert_eq!((x, y), (200, 3900));
        assert!(size > 0);
        assert!(t.int_low(), "the last 0x80 turns PENIRQ back on");
        t.touch(0, 160, 120, true);
        let (x, y, _) = lovyangfx(&mut t).unwrap();
        assert_eq!((x, y), (Xpt2046::scale(160, 320, 200, 3900), Xpt2046::scale(120, 240, 200, 3900)));
        t.touch(0, 0, 0, false);
        assert!(!t.int_low());
    }

    #[test]
    fn linux_style_16_clock_reads_and_8_bit_mode() {
        // ads7846.c: READ_X with the ADC left on (PD0 = 1) disables PENIRQ, the result >> 3
        let mut t = Xpt2046::new(100, 100);
        t.touch(0, 99, 0, true);
        t.select(true);
        let r = t.exchange(&[0x80 | 5 << 4 | 0x01, 0, 0]);
        assert_eq!((u16::from_be_bytes([r[1], r[2]]) >> 3) & 0xfff, 3900);
        assert!(!t.int_low(), "PD0 = 1: no pen interrupt");
        let r = t.exchange(&[0x80 | 1 << 4 | 0x08, 0]);
        assert_eq!(r[1], (200 >> 4) >> 1, "8-bit Y: the busy bit, then D7..D1");
        let r = t.exchange(&[0x80 | 5 << 4 | 0x08, 0, 0]);
        assert_eq!((u16::from_be_bytes([r[1], r[2]]) >> 7) as u8, (3900 >> 4) as u8);
        t.select(false);
    }

    /// On an SPI controller: a full-duplex transfer of a control byte and two fillers returns
    /// the reading, a half-duplex one reads it after the control byte; the select going high
    /// abandons what was left.
    #[test]
    fn answers_through_an_spi_controller() {
        use crate::SpiDevice;
        let mut t = Xpt2046::new(320, 240);
        t.touch(0, 319, 0, true);
        let r = t.transfer(&[0xd0, 0, 0], 3, true);
        assert_eq!(u16::from_be_bytes([r[1], r[2]]) >> 3, 3900);
        SpiDevice::deselect(&mut t);
        let r = t.transfer(&[0xd0], 2, false);
        assert_eq!(u16::from_be_bytes([r[0], r[1]]) >> 3, 3900);
        SpiDevice::deselect(&mut t);
    }
}
