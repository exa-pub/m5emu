//! SmartSens SC101IOT, 1 MP (1280 × 720), SCCB address 0x68, YUV 4:2:2 only. It uses "I2C
//! paging mode" (esp32-camera's `sc101iot.c`): register 0xF0 holds the high byte of a 16-bit
//! register address, an SCCB register byte the low one. Facts from esp32-camera's `sc101iot.c`
//! and `sc101iot_settings.h` (pinned in the README); no datasheet is at hand.
//!
//! Modelled:
//! - sensor ID 0xF7/0xF8 = 0xDA/0x4A, read-only and without a page (esp32-camera reads them
//!   before writing 0xF0);
//! - the output window: H start/end {0x0172[3:0], 0x0170} / {0x0172[7:4], 0x0171}, V start/end
//!   {0x0175[3:0], 0x0173} / {0x0175[7:4], 0x0174}, the size being end − start (`set_window`);
//! - mirror 0x3221 bits 2:1, flip 0x3221 bits 6:5, colour bar 0x0100 bit 7;
//! - output YCbYCr (YUYV), the "outformat=0" of the settings file's header.
//!
//! Guesses (README): that 0xF0..0xFF answer on every page; power-on values (the full 1280 × 720
//! window, as the default table writes it).
use crate::camera::{CameraSensor, Output, PixelFormat, TestPattern, YuvOrder};
use crate::RegPtr;
use esp_periph::i2c::I2cDevice;
use std::collections::HashMap;

pub const ADDRESS: u8 = 0x68;
pub const PAGE: u8 = 0xf0;
pub const ID_HIGH: u8 = 0xf7;
pub const ID_LOW: u8 = 0xf8;
pub const H_START: u16 = 0x0170;
pub const MIRROR_FLIP: u16 = 0x3221;
pub const COLOR_BAR: u16 = 0x0100;
pub const ARRAY: (u32, u32) = (1280, 720);

#[derive(emu_snap::Snap)]
pub struct Sc101iot {
    regs: HashMap<u16, u8>,
    common: [u8; 16],
    p: RegPtr,
    reset: bool,
    power_down: bool,
}

impl Default for Sc101iot { fn default() -> Self { Self::new() } }

impl Sc101iot {
    pub fn new() -> Self {
        let mut c = Sc101iot { regs: HashMap::new(), common: [0; 16], p: RegPtr::default(), reset: false, power_down: false };
        c.defaults();
        c
    }
    fn defaults(&mut self) {
        self.regs.clear();
        self.common = [0; 16];
        self.common[(ID_HIGH - 0xf0) as usize] = 0xda;
        self.common[(ID_LOW - 0xf0) as usize] = 0x4a;
        for (r, v) in [(0x0170, 0x02), (0x0171, 0x02), (0x0172, 0x50), (0x0173, 0x02), (0x0174, 0xd2), (0x0175, 0x20)] { self.regs.insert(r, v); }
    }
    pub fn reg(&self, r: u16) -> u8 { self.regs.get(&r).copied().unwrap_or(0) }
    fn page(&self) -> u16 { (self.common[0] as u16) << 8 }
    fn read_reg(&self, r: u8) -> u8 { if r >= 0xf0 { self.common[(r - 0xf0) as usize] } else { self.reg(self.page() | r as u16) } }
    fn write_reg(&mut self, r: u8, v: u8) {
        match r {
            ID_HIGH | ID_LOW => {}
            0xf0.. => self.common[(r - 0xf0) as usize] = v,
            _ => { self.regs.insert(self.page() | r as u16, v); }
        }
    }
    fn span(&self, lo_start: u16, lo_end: u16, hi: u16) -> (u32, u32) {
        let h = self.reg(hi) as u32;
        ((h & 0x0f) << 8 | self.reg(lo_start) as u32, (h >> 4) << 8 | self.reg(lo_end) as u32)
    }
    pub fn output_size(&self) -> (u32, u32) {
        let ((hs, he), (vs, ve)) = (self.span(H_START, H_START + 1, H_START + 2), self.span(H_START + 3, H_START + 4, H_START + 5));
        (he.saturating_sub(hs), ve.saturating_sub(vs))
    }
    fn window(&self) -> [f32; 4] {
        let ((hs, he), (vs, ve)) = (self.span(H_START, H_START + 1, H_START + 2), self.span(H_START + 3, H_START + 4, H_START + 5));
        let f = |a: u32, m: u32| (a as f32 / m as f32).clamp(0.0, 1.0);
        let w = [f(hs, ARRAY.0), f(vs, ARRAY.1), f(he, ARRAY.0), f(ve, ARRAY.1)];
        if w[2] > w[0] && w[3] > w[1] { w } else { crate::camera::FULL }
    }
}

impl I2cDevice for Sc101iot {
    fn start(&mut self, read: bool) -> bool { self.p.start(read); !self.reset && !self.power_down }
    fn write(&mut self, b: u8) -> bool { if let Some(r) = self.p.write(b) { self.write_reg(r, b); self.p.ptr = self.p.ptr.wrapping_add(1); } true }
    fn read(&mut self) -> u8 { let v = self.read_reg(self.p.ptr); self.p.ptr = self.p.ptr.wrapping_add(1); v }
}

impl CameraSensor for Sc101iot {
    fn chip(&self) -> &'static str { "SC101IOT" }
    fn output(&self) -> Option<Output> {
        if self.reset || self.power_down { return None; }
        let (width, height) = self.output_size();
        if width == 0 || height == 0 { return None; }
        let m = self.reg(MIRROR_FLIP);
        Some(Output { width, height, format: PixelFormat::Yuv422(YuvOrder::Yuyv), hmirror: m & 0x06 != 0, vflip: m & 0x60 != 0,
                      pattern: (self.reg(COLOR_BAR) & 0x80 != 0).then_some(TestPattern::ColorBars), jpeg_quality: 0, window: self.window() })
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

    /// esp32-camera's `set_reg` (sc101iot.c): the high byte into 0xF0, then the low byte.
    fn set_reg(c: &mut Sc101iot, reg: u16, v: u8) { sccb_write8(c, PAGE, (reg >> 8) as u8); sccb_write8(c, reg as u8, v); }
    fn get_reg(c: &mut Sc101iot, reg: u16) -> u8 { sccb_write8(c, PAGE, (reg >> 8) as u8); sccb_read8(c, reg as u8).unwrap() }
    fn set_reg_bits(c: &mut Sc101iot, reg: u16, offset: u8, length: u8, value: u8) {
        let mask = ((1u16 << length) - 1) as u8;
        let v = get_reg(c, reg);
        set_reg(c, reg, (v & !(mask << offset)) | ((value << offset) & (mask << offset)));
    }

    #[test]
    fn esp32_camera_detects_it_and_sets_a_vga_window() {
        let mut c = Sc101iot::new();
        // sc101iot_detect, then sc030iot_detect at the same address reads its own ID regs (0xF7/0xF8 too)
        let pid = (sccb_read8(&mut c, ID_HIGH).unwrap() as u16) << 8 | sccb_read8(&mut c, ID_LOW).unwrap() as u16;
        assert_eq!(pid, 0xda4a);
        assert_eq!(c.output().unwrap().width, 1280);
        // set_framesize(VGA): offsets (1280 - 640) / 2, (720 - 480) / 2 through set_window
        let (ox, oy, w, h) = (320u32, 120u32, 640u32, 480u32);
        for (r, v) in [(0x0170, ox & 0xff), (0x0171, (ox + w) & 0xff), (0x0172, ((ox >> 8) & 0x0f) | (((ox + w) >> 4) & 0xf0)),
                       (0x0173, oy & 0xff), (0x0174, (oy + h) & 0xff), (0x0175, ((oy >> 8) & 0x0f) | (((oy + h) >> 4) & 0xf0))] {
            set_reg(&mut c, r, v as u8);
        }
        let o = c.output().unwrap();
        assert_eq!((o.width, o.height, o.format), (640, 480, PixelFormat::Yuv422(YuvOrder::Yuyv)));
        assert!((o.window[0] - 0.25).abs() < 1e-4 && (o.window[2] - 0.75).abs() < 1e-4);
        set_reg_bits(&mut c, MIRROR_FLIP, 1, 2, 3);
        set_reg_bits(&mut c, MIRROR_FLIP, 5, 2, 3);
        set_reg_bits(&mut c, COLOR_BAR, 7, 1, 1);
        let o = c.output().unwrap();
        assert!(o.hmirror && o.vflip && o.pattern == Some(TestPattern::ColorBars));
        assert_eq!(get_reg(&mut c, MIRROR_FLIP), 0x66);
    }
}
