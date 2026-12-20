//! SmartSens SC2336, 2 MP (1920 × 1080), RAW Bayer (BGGR) over MIPI-CSI, SCCB address 0x30 with
//! 16-bit register addresses. Facts from esp_cam_sensor's `sc2336.c`, `sc2336_regs.h` and its mode
//! tables (`sc2336_mipi_2lane_24Minput_*.h`, pinned in the README); no datasheet is at hand.
//!
//! Modelled:
//! - sensor ID 0x3107/0x3108 = 0xCB/0x3A, read-only;
//! - streaming: 0x0100 bit 0 (`SC2336_REG_SLEEP_MODE`; 0 is standby);
//! - the output size {0x3208, 0x3209} × {0x320A, 0x320B}, which every mode table writes (1920 ×
//!   1080 at power-on);
//! - RAW8 when 0x3031[3:0] is 8 (the RAW8 tables write 0x08), RAW10 otherwise (0x0A, the reset value
//!   the RAW10 tables keep);
//! - mirror 0x3221 bits 2:1 and flip bits 6:5 (`sc2336_set_mirror`, `sc2336_set_vflip`), the
//!   colour-bar test pattern 0x4501 bit 3 (`sc2336_set_test_pattern`);
//! - the Bayer order BGGR of every format the driver lists.
//!
//! Guesses (README): the power-on output size; that the output window is the centre of the array
//! (the tables' crop registers 0x3200..0x3207 are kept but the scene is not cropped by them).
use crate::camera::{Bayer, CameraSensor, Output, PixelFormat, RegPtr16, TestPattern, FULL};
use esp_periph::i2c::I2cDevice;

pub const ADDRESS: u8 = 0x30;
pub const ID_HIGH: u16 = 0x3107;
pub const ID_LOW: u16 = 0x3108;
pub const STREAM: u16 = 0x0100;
pub const FORMAT: u16 = 0x3031;
pub const OUT_WIDTH: u16 = 0x3208;
pub const OUT_HEIGHT: u16 = 0x320a;
pub const MIRROR_FLIP: u16 = 0x3221;
pub const TEST_PATTERN: u16 = 0x4501;
pub const ARRAY: (u32, u32) = (1920, 1080);

#[derive(emu_snap::Snap)]
pub struct Sc2336 {
    regs: Box<[u8; 0x10000]>,
    p: RegPtr16,
    reset: bool,
    power_down: bool,
}

impl Default for Sc2336 { fn default() -> Self { Self::new() } }

impl Sc2336 {
    pub fn new() -> Self {
        let mut c = Sc2336 { regs: Box::new([0; 0x10000]), p: RegPtr16::default(), reset: false, power_down: false };
        c.defaults();
        c
    }
    fn defaults(&mut self) {
        self.regs.fill(0);
        for (r, v) in [(ID_HIGH, 0xcb), (ID_LOW, 0x3a), (FORMAT, 0x0a), (OUT_WIDTH, 0x07), (OUT_WIDTH + 1, 0x80), (OUT_HEIGHT, 0x04), (OUT_HEIGHT + 1, 0x38)] {
            self.regs[r as usize] = v;
        }
    }
    pub fn reg(&self, r: u16) -> u8 { self.regs[r as usize] }
    fn write_reg(&mut self, r: u16, v: u8) { if r != ID_HIGH && r != ID_LOW { self.regs[r as usize] = v; } }
    fn word(&self, r: u16) -> u32 { (self.reg(r) as u32) << 8 | self.reg(r + 1) as u32 }
    pub fn output_size(&self) -> (u32, u32) { (self.word(OUT_WIDTH), self.word(OUT_HEIGHT)) }
}

impl I2cDevice for Sc2336 {
    fn start(&mut self, read: bool) -> bool { self.p.start(read); !self.reset && !self.power_down }
    fn write(&mut self, b: u8) -> bool { if let Some(r) = self.p.write(b) { self.write_reg(r, b); } true }
    fn read(&mut self) -> u8 { let r = self.p.read(); self.reg(r) }
}

impl CameraSensor for Sc2336 {
    fn chip(&self) -> &'static str { "SC2336" }
    fn output(&self) -> Option<Output> {
        if self.reset || self.power_down || self.reg(STREAM) & 1 == 0 { return None; }
        // the output window is read out of the pixel array: a size register beyond it gives
        // the whole array (**guess**: no datasheet says what a larger size does; the frame must
        // not grow with a raw 16-bit register)
        let (width, height) = self.output_size();
        if width == 0 || height == 0 { return None; }
        let (width, height) = (width.min(ARRAY.0), height.min(ARRAY.1));
        let m = self.reg(MIRROR_FLIP);
        let bits = if self.reg(FORMAT) & 0x0f == 0x08 { 8 } else { 10 };
        // the window: the output's share of the array, centred
        let (fw, fh) = ((width as f32 / ARRAY.0 as f32).min(1.0), (height as f32 / ARRAY.1 as f32).min(1.0));
        let window = if fw >= 1.0 && fh >= 1.0 { FULL } else { [(1.0 - fw) / 2.0, (1.0 - fh) / 2.0, (1.0 + fw) / 2.0, (1.0 + fh) / 2.0] };
        Some(Output { width, height, format: PixelFormat::Raw { bits, order: Bayer::Bggr }, hmirror: m & 0x06 != 0, vflip: m & 0x60 != 0,
                      pattern: (self.reg(TEST_PATTERN) & 0x08 != 0).then_some(TestPattern::ColorBars), jpeg_quality: 0, window })
    }
    fn set_reset(&mut self, asserted: bool) {
        if self.reset && !asserted { self.defaults(); }
        self.reset = asserted;
    }
    fn set_power_down(&mut self, on: bool) { self.power_down = on; }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::camera::tests::*;

    #[test]
    fn esp_cam_sensor_detects_it_and_streams_raw8_1024x600() {
        let mut c = Sc2336::new();
        let pid = (sccb_read16(&mut c, ID_HIGH).unwrap() as u16) << 8 | sccb_read16(&mut c, ID_LOW).unwrap() as u16;
        assert_eq!(pid, 0xcb3a);
        assert!(c.output().is_none(), "in standby until 0x0100 bit 0");
        // part of sc2336_mipi_2lane_24Minput_1024x600_raw8_30fps.h
        for (r, v) in [(0x3031, 0x08), (0x3208, 0x04), (0x3209, 0x00), (0x320a, 0x02), (0x320b, 0x58)] { sccb_write16(&mut c, r, v); }
        sccb_write16(&mut c, STREAM, 1);
        let o = c.output().unwrap();
        assert_eq!((o.width, o.height, o.format), (1024, 600, PixelFormat::Raw { bits: 8, order: Bayer::Bggr }));
        let card = crate::camera::TestCard::new();
        let f = crate::camera::frame(&o, crate::camera::CameraSource::scene(&card).0, 0);
        assert_eq!(f.len(), 1024 * 600);
    }

    #[test]
    fn an_output_size_beyond_the_array_reads_out_the_array() {
        let mut c = Sc2336::new();
        for (r, v) in [(0x3208, 0xff), (0x3209, 0xff), (0x320a, 0xff), (0x320b, 0xff)] { sccb_write16(&mut c, r, v); }
        sccb_write16(&mut c, STREAM, 1);
        let o = c.output().unwrap();
        assert_eq!((o.width, o.height), ARRAY);
        let card = crate::camera::TestCard::new();
        assert!(crate::camera::frame(&o, crate::camera::CameraSource::scene(&card).0, 0).len() >= (ARRAY.0 * ARRAY.1) as usize);
    }
}
