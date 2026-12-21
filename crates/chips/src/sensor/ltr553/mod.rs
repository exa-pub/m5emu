//! Lite-On LTR-553ALS ambient-light and proximity sensor (I2C 0x23), with the light-only
//! LTR-303ALS / LTR-329ALS (I2C 0x29) of the same register family as a variant. From SensorLib,
//! Adafruit's LTR-329/303 driver, Mixly and Linux (pinned in the READMEs):
//!
//! - ALS_CONTR 80h (ALS active b0, software reset b1, gain 4:2 = 1/2/4/8/–/–/48/96×),
//!   PS_CONTR 81h (11b in 1:0 = PS active), PS_LED 82h, PS_N_PULSES 83h, PS_MEAS_RATE 84h,
//!   ALS_MEAS_RATE 85h (integration 5:3 = 100/50/200/400/150/250/300/350 ms, repeat 2:0 =
//!   50/100/200/500/1000/2000 ms), PS rate 3:0 = 50/70/100/200/500/1000/2000 ms, 8 = 10 ms, PART_ID 86h, MANUFAC_ID 87h = 05h, ALS data CH1 88h/89h
//!   then CH0 8Ah/8Bh, little end first, STATUS 8Ch (ALS invalid b7, ALS new data b2, PS new
//!   data b0), PS data 8Dh/8Eh (11 bits), INTERRUPT 8Fh, thresholds 90h..9Ah, persist 9Eh
//!   ([SensorLTR553.hpp L81-L193], [L558-L596], [Adafruit_LTR329_LTR303.h L26-L38],
//!   [Adafruit_LTR329_LTR303.cpp L49-L100], [L222-L240]).
//! - CH0 sees visible and infrared light, CH1 infrared only ([Adafruit_LTR329_LTR303.cpp
//!   L224-L230]). PART_ID: LTR-303 / LTR-329 read A0h ([Adafruit .cpp L60-L63]; Linux compares
//!   the high nibble, [ltr501.c L1234-L1257]).
//!
//! The host's `Light` becomes the counts for which the lux formula the drivers use gives it back
//! (1.7743 CH0 + 1.1059 CH1 while CH1 / (CH0 + CH1) < 0.45, two more pieces above, per gain and
//! 100 ms of integration, [ltr_als_ps.cpp L463-L481]), with CH1 = CH0 × the infrared share, both
//! saturating at 65535; PS = proximity × 2047. A measurement completes every repeat
//! period (at least the integration time) while the channel is active.
//!
//! Guesses: LTR-553 PART_ID reads 92h; the new-data bits clear when the last data byte of the
//! channel is read; the power-on rates are ALS_MEAS_RATE 03h and PS_MEAS_RATE 02h; a PS
//! measurement takes 10 ms at the shortest; a new ALS_MEAS_RATE restarts the integration; the INT output, thresholds and persistence, PS
//! offset and the LED settings do not change what is reported.
//!
//! [SensorLTR553.hpp L81-L193]: https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/sensor/light_sensor/SensorLTR553.hpp#L81-L193
//! [L558-L596]: https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/sensor/light_sensor/SensorLTR553.hpp#L558-L596
//! [Adafruit_LTR329_LTR303.h L26-L38]: https://github.com/adafruit/Adafruit_LTR329_LTR303/blob/5c001574c5699a9e42775682e3a1766433ea2923/Adafruit_LTR329_LTR303.h#L26-L38
//! [Adafruit_LTR329_LTR303.cpp L49-L100]: https://github.com/adafruit/Adafruit_LTR329_LTR303/blob/5c001574c5699a9e42775682e3a1766433ea2923/Adafruit_LTR329_LTR303.cpp#L49-L100
//! [L222-L240]: https://github.com/adafruit/Adafruit_LTR329_LTR303/blob/5c001574c5699a9e42775682e3a1766433ea2923/Adafruit_LTR329_LTR303.cpp#L222-L240
//! [Adafruit_LTR329_LTR303.cpp L224-L230]: https://github.com/adafruit/Adafruit_LTR329_LTR303/blob/5c001574c5699a9e42775682e3a1766433ea2923/Adafruit_LTR329_LTR303.cpp#L224-L230
//! [Adafruit .cpp L60-L63]: https://github.com/adafruit/Adafruit_LTR329_LTR303/blob/5c001574c5699a9e42775682e3a1766433ea2923/Adafruit_LTR329_LTR303.cpp#L60-L63
//! [ltr501.c L1234-L1257]: https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/iio/light/ltr501.c#L1234-L1257
//! [ltr_als_ps.cpp L463-L481]: https://github.com/esphome/esphome/blob/e7756d910d1228a6e7b5d4227cc49322ab385fee/esphome/components/ltr_als_ps/ltr_als_ps.cpp#L463-L481
use super::{Light, LightSensor};
use crate::RegPtr;
use esp_periph::i2c::I2cDevice;

#[derive(Clone, Copy, Debug, PartialEq, Eq, emu_snap::Snap)]
pub enum Variant {
    /// light and proximity
    Ltr553,
    /// light only (also the LTR-329)
    Ltr303,
}

#[derive(emu_snap::Snap)]
pub struct Ltr553 {
    pub variant: Variant,
    pub regs: [u8; 0x20],
    p: RegPtr,
    pub light: Light,
    now: u64,
    /// when the next ALS / PS result is due while active
    als_due: Option<u64>,
    ps_due: Option<u64>,
    /// latched results: CH1, CH0, PS
    ch: [u16; 2],
    ps: u16,
    status: u8,
}

const GAIN: [f64; 8] = [1.0, 2.0, 4.0, 8.0, 1.0, 1.0, 48.0, 96.0];
const INTEGRATION_MS: [u64; 8] = [100, 50, 200, 400, 150, 250, 300, 350];
const REPEAT_MS: [u64; 8] = [50, 100, 200, 500, 1000, 2000, 2000, 2000];
const PS_REPEAT_MS: [u64; 16] = [50, 70, 100, 200, 500, 1000, 2000, 2000, 10, 2000, 2000, 2000, 2000, 2000, 2000, 2000];

impl Ltr553 {
    pub fn new(variant: Variant) -> Self {
        let mut c = Ltr553 { variant, regs: [0; 0x20], p: RegPtr::default(), light: Light::default(), now: 0, als_due: None, ps_due: None, ch: [0; 2], ps: 0, status: 0 };
        c.reset();
        c
    }
    fn reset(&mut self) {
        self.regs = [0; 0x20];
        self.regs[0x05] = 0x03;
        self.regs[0x04] = 0x02;
        self.regs[0x06] = if self.variant == Variant::Ltr553 { 0x92 } else { 0xa0 };
        self.regs[0x07] = 0x05;
        self.als_due = None; self.ps_due = None; self.ch = [0; 2]; self.ps = 0; self.status = 0;
    }
    fn als_active(&self) -> bool { self.regs[0x00] & 0x01 != 0 }
    fn ps_active(&self) -> bool { self.variant == Variant::Ltr553 && self.regs[0x01] & 0x03 == 0x03 }
    fn gain_code(&self) -> usize { ((self.regs[0x00] >> 2) & 7) as usize }
    fn integration_ms(&self) -> u64 { INTEGRATION_MS[((self.regs[0x05] >> 3) & 7) as usize] }
    fn als_period_ns(&self) -> u64 { REPEAT_MS[(self.regs[0x05] & 7) as usize].max(self.integration_ms()) * 1_000_000 }
    fn ps_period_ns(&self) -> u64 { PS_REPEAT_MS[(self.regs[0x04] & 0x0f) as usize] * 1_000_000 }
    /// The counts the channels would read for the current light: (CH1, CH0).
    pub fn counts(&self) -> (u16, u16) {
        let share = self.light.infrared.clamp(0.0, 1.0) as f64;
        let ratio = share / (1.0 + share);
        let lux_per_count = if ratio < 0.45 { 1.7743 + 1.1059 * share } else { 4.2785 - 1.9548 * share };   // a share of 1 is a ratio of 0.5
        let ch0 = self.light.lux.max(0.0) as f64 / lux_per_count * GAIN[self.gain_code()] * self.integration_ms() as f64 / 100.0;
        let ch1 = ch0 * share;
        (ch1.round().min(65535.0) as u16, ch0.round().min(65535.0) as u16)
    }
    fn measure(&mut self) {
        if let Some(due) = self.als_due {
            if self.now >= due {
                let (c1, c0) = self.counts();
                self.ch = [c1, c0];
                self.status = (self.status & !0x70) | 0x04 | ((self.gain_code() as u8) << 4);
                let period = self.als_period_ns();
                self.als_due = Some(due + period * ((self.now - due) / period + 1));
            }
        }
        if let Some(due) = self.ps_due {
            if self.now >= due {
                self.ps = (self.light.proximity.clamp(0.0, 1.0) * 2047.0).round() as u16;
                self.status |= 0x01;
                let period = self.ps_period_ns();
                self.ps_due = Some(due + period * ((self.now - due) / period + 1));
            }
        }
    }
    fn reg(&mut self, r: u8) -> u8 {
        self.measure();
        match r {
            0x88 => self.ch[0] as u8,
            0x89 => (self.ch[0] >> 8) as u8,
            0x8a => self.ch[1] as u8,
            0x8b => { self.status &= !0x04; (self.ch[1] >> 8) as u8 }
            0x8c => self.status,
            0x8d if self.variant == Variant::Ltr553 => self.ps as u8,
            0x8e if self.variant == Variant::Ltr553 => { self.status &= !0x01; (self.ps >> 8) as u8 & 0x07 }
            0x80..=0x9f => self.regs[(r - 0x80) as usize],
            _ => 0,
        }
    }
    fn set_reg(&mut self, r: u8, v: u8) {
        self.measure();
        match r {
            0x80 => {
                if v & 0x02 != 0 { self.reset(); return; }
                let was = self.als_active();
                self.regs[0] = v & 0x1d;
                if self.als_active() && !was { self.als_due = Some(self.now + self.integration_ms() * 1_000_000); }
                if !self.als_active() { self.als_due = None; }
            }
            0x81 if self.variant == Variant::Ltr553 => {
                let was = self.ps_active();
                self.regs[1] = v & 0x23;
                if self.ps_active() && !was { self.ps_due = Some(self.now + 10_000_000); }
                if !self.ps_active() { self.ps_due = None; }
            }
            0x85 => { self.regs[5] = v; if self.als_active() { self.als_due = Some(self.now + self.integration_ms() * 1_000_000); } }
            0x86..=0x8e => {}                                          // read-only
            0x82..=0x9f => self.regs[(r - 0x80) as usize] = v,
            _ => {}
        }
    }
}

impl I2cDevice for Ltr553 {
    fn start(&mut self, read: bool) -> bool { self.p.start(read); true }
    fn write(&mut self, b: u8) -> bool {
        if let Some(r) = self.p.write(b) { self.set_reg(r, b); self.p.ptr = r.wrapping_add(1); }
        true
    }
    fn read(&mut self) -> u8 { let r = self.p.ptr; self.p.ptr = r.wrapping_add(1); self.reg(r) }
}

impl LightSensor for Ltr553 {
    fn set_light(&mut self, l: Light) { self.light = l; }
    fn light(&self) -> Light { self.light }
    fn advance(&mut self, now: u64) { self.now = now; }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn wr(c: &mut Ltr553, r: u8, v: u8) { c.start(false); c.write(r); c.write(v); c.stop(); }
    fn rd(c: &mut Ltr553, r: u8, n: usize) -> Vec<u8> { c.start(false); c.write(r); c.start(true); let v = (0..n).map(|_| c.read()).collect(); c.stop(); v }

    #[test]
    fn mixly_configure_and_read_light_and_proximity() {
        let mut c = Ltr553::new(Variant::Ltr553);
        c.set_light(Light { lux: 250.0, infrared: 0.25, proximity: 0.5 });
        // LTR_553ALS.__init__: manufacturer 05h; _configure with gain 1×
        assert_eq!(rd(&mut c, 0x87, 1), [0x05]);
        wr(&mut c, 0x80, 0x01);
        wr(&mut c, 0x81, 0x03);
        wr(&mut c, 0x82, 0x5b);
        wr(&mut c, 0x83, 0x0a);
        wr(&mut c, 0x84, 0x08);                       // PS every 10 ms
        wr(&mut c, 0x85, 0x12);                       // ALS 200 ms integration, 200 ms repeat
        c.advance(150_000_000);
        assert_eq!(rd(&mut c, 0x8c, 1)[0] & 0x05, 0x01, "PS ready, ALS still integrating");
        c.advance(210_000_000);
        let s = rd(&mut c, 0x8c, 1)[0];
        assert_eq!(s & 0x84, 0x04, "ALS new data, valid");
        let d = rd(&mut c, 0x88, 4);
        let (ch1, ch0) = (u16::from_le_bytes([d[0], d[1]]), u16::from_le_bytes([d[2], d[3]]));
        // ltr_als_ps.cpp's formula at 200 ms and gain 1×
        assert!(((1.7743 * ch0 as f64 + 1.1059 * ch1 as f64) / 2.0 - 250.0).abs() < 2.0, "{ch0} {ch1}");
        let p = rd(&mut c, 0x8d, 2);
        assert_eq!(u16::from_le_bytes([p[0], p[1]]), 1024);
        assert_eq!(rd(&mut c, 0x8c, 1)[0] & 0x05, 0, "both read");
    }

    #[test]
    fn adafruit_ltr303_begin_and_read_both_channels() {
        let mut c = Ltr553::new(Variant::Ltr303);
        // begin(): part id A0h, manufacturer 05h, soft reset (bit 1, read-modify-write), enable, enabled()
        assert_eq!(rd(&mut c, 0x86, 1), [0xa0]);
        assert_eq!(rd(&mut c, 0x87, 1), [0x05]);
        let v = rd(&mut c, 0x80, 1)[0];
        wr(&mut c, 0x80, v | 0x02);
        assert_eq!(rd(&mut c, 0x80, 1)[0] & 0x02, 0, "reset clears itself");
        let v = rd(&mut c, 0x80, 1)[0];
        wr(&mut c, 0x80, v | 0x01);
        assert_eq!(rd(&mut c, 0x80, 1)[0] & 0x01, 0x01);
        wr(&mut c, 0x80, 0x01 | (3 << 2));            // 8× gain
        c.set_light(Light { lux: 10.0, infrared: 0.5, proximity: 0.0 });
        c.advance(600_000_000);
        assert_eq!(rd(&mut c, 0x8c, 1)[0] & 0x04, 0x04, "newDataAvailable");
        // readBothChannels: four bytes from CH1, little end first
        let d = rd(&mut c, 0x88, 4);
        let both = u32::from_le_bytes([d[0], d[1], d[2], d[3]]);
        let (ch0, ch1) = ((both >> 16) as f64, (both & 0xffff) as f64);
        assert!(((1.7743 * ch0 + 1.1059 * ch1) / 8.0 - 10.0).abs() < 0.3, "{ch0} {ch1}: 10 lux at 8×, 100 ms");
        assert_eq!(rd(&mut c, 0x8c, 1)[0] & 0x80, 0, "valid");
    }
}
