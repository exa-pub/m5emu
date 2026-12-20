//! OmniVision OV5640 (5 MP) and its smaller sibling OV3660 (3 MP): SCCB address 0x3C, 16-bit
//! register addresses, one model with a `Variant`. esp32-camera drives both through the same
//! registers with the same values (its `ov3660_regs.h` and `ov5640_regs.h` define the same
//! names at the same addresses; `set_image_options`, `set_framesize`, the format tables are
//! line for line alike), so they share a register map here; only the chip ID and the pixel
//! array differ. Linux's `ov5640.c` names the format codes.
//!
//! Modelled:
//! - chip ID 0x300A/0x300B: 0x56/0x40 (OV5640), 0x36/0x60 (OV3660); read-only;
//! - SYSTEM_CTROL0 0x3008: bit 7 software reset (all registers back to their defaults), bit 6
//!   power down (no output);
//! - the array window X/Y_ADDR_ST/END 0x3800..0x3807 and the DVP output size 0x3808..0x380B;
//! - TIMING_TC_REG20 0x3820 bits 2:1 vertical flip, REG21 0x3821 bits 2:1 mirror, bit 5 JPEG;
//! - FORMAT_CTRL00 0x4300 with the ISP format mux 0x501F: Y8 0x1x, YUV 4:2:2 0x3x (0x30 YUYV,
//!   0x3F UYVY), RGB565 0x6x (0x61 big-endian, 0x6F little-endian) — Linux `ov5640_dvp_formats`;
//! - COMPRESSION_CTRL07 0x4407 bits 5:0, the JPEG quantisation scale;
//! - PRE_ISP_TEST_SETTING_1 0x503D: bit 7 enable, bits 1:0 bars / random / squares / black
//!   (Linux `OV5640_TEST_*`; esp32-camera writes 0xC0, rolling bars).
//!
//! Guesses (README): power-on values other than the ID (full-array output, YUYV, QS 12); the
//! YUV orders 0x31..0x33 (taken as YVYU, UYVY, VYUY) and RGB565 orders other than 0x61/0x6F
//! (taken as big-endian); scaling, binning, subsampling and the ISP offsets do not change the
//! picture beyond the window and the output size.
use crate::camera::{quality_from_qs, CameraSensor, Output, PixelFormat, RegPtr16, TestPattern, YuvOrder};
use esp_periph::i2c::I2cDevice;

pub const ADDRESS: u8 = 0x3c;
pub const SYSTEM_CTROL0: u16 = 0x3008;
pub const CHIP_ID_H: u16 = 0x300a;
pub const CHIP_ID_L: u16 = 0x300b;
pub const X_ADDR_ST_H: u16 = 0x3800;
pub const X_OUTPUT_SIZE_H: u16 = 0x3808;
pub const TIMING_TC_REG20: u16 = 0x3820;
pub const TIMING_TC_REG21: u16 = 0x3821;
pub const FORMAT_CTRL00: u16 = 0x4300;
pub const COMPRESSION_CTRL07: u16 = 0x4407;
pub const ISP_CONTROL_01: u16 = 0x5001;
pub const FORMAT_CTRL: u16 = 0x501f;
pub const PRE_ISP_TEST_SETTING_1: u16 = 0x503d;

#[derive(Clone, Copy, Debug, PartialEq, Eq, emu_snap::Snap)]
pub enum Variant { Ov5640, Ov3660 }
impl Variant {
    pub fn name(self) -> &'static str { match self { Variant::Ov5640 => "OV5640", Variant::Ov3660 => "OV3660" } }
    /// 0x300A, 0x300B
    pub fn chip_id(self) -> [u8; 2] { match self { Variant::Ov5640 => [0x56, 0x40], Variant::Ov3660 => [0x36, 0x60] } }
    /// The addressable pixel array: the 4:3 row of esp32-camera's `ratio_table` ends at
    /// 2623, 1951 (OV5640) and 2079, 1547 (OV3660).
    pub fn array(self) -> (u32, u32) { match self { Variant::Ov5640 => (2624, 1952), Variant::Ov3660 => (2080, 1548) } }
    /// The largest output, esp32-camera's FRAMESIZE_5MP / FRAMESIZE_QXGA.
    pub fn max_output(self) -> (u32, u32) { match self { Variant::Ov5640 => (2592, 1944), Variant::Ov3660 => (2048, 1536) } }
}

#[derive(emu_snap::Snap)]
pub struct Ov5640 {
    pub variant: Variant,
    regs: Box<[u8; 0x10000]>,
    p: RegPtr16,
    reset: bool,
    power_down: bool,
    pub writes: u64,
}

impl Ov5640 {
    pub fn new(variant: Variant) -> Self {
        let mut c = Ov5640 { variant, regs: Box::new([0; 0x10000]), p: RegPtr16::default(), reset: false, power_down: false, writes: 0 };
        c.defaults();
        c
    }
    fn defaults(&mut self) {
        self.regs.fill(0);
        let [h, l] = self.variant.chip_id();
        let (aw, ah) = self.variant.array();
        let (ow, oh) = self.variant.max_output();
        self.put16(X_ADDR_ST_H, 0); self.put16(X_ADDR_ST_H + 2, 0);
        self.put16(X_ADDR_ST_H + 4, aw as u16 - 1); self.put16(X_ADDR_ST_H + 6, ah as u16 - 1);
        self.put16(X_OUTPUT_SIZE_H, ow as u16); self.put16(X_OUTPUT_SIZE_H + 2, oh as u16);
        for (r, v) in [(CHIP_ID_H, h), (CHIP_ID_L, l), (SYSTEM_CTROL0, 0x02), (0x302a, 0xb0), (FORMAT_CTRL00, 0x30), (COMPRESSION_CTRL07, 0x0c)] { self.regs[r as usize] = v; }
    }
    fn put16(&mut self, r: u16, v: u16) { self.regs[r as usize] = (v >> 8) as u8; self.regs[r as usize + 1] = v as u8; }
    pub fn reg(&self, r: u16) -> u8 { self.regs[r as usize] }
    fn reg16(&self, r: u16, mask_hi: u8) -> u32 { ((self.reg(r) & mask_hi) as u32) << 8 | self.reg(r + 1) as u32 }
    fn write_reg(&mut self, r: u16, v: u8) {
        self.writes += 1;
        match r {
            CHIP_ID_H | CHIP_ID_L => {}
            SYSTEM_CTROL0 if v & 0x80 != 0 => { self.defaults(); self.regs[r as usize] = v & 0x7f; }
            _ => self.regs[r as usize] = v,
        }
    }
    pub fn output_size(&self) -> (u32, u32) { (self.reg16(X_OUTPUT_SIZE_H, 0x0f), self.reg16(X_OUTPUT_SIZE_H + 2, 0x07)) }
    fn window(&self) -> [f32; 4] {
        let (aw, ah) = self.variant.array();
        let (sx, sy) = (self.reg16(X_ADDR_ST_H, 0x0f), self.reg16(X_ADDR_ST_H + 2, 0x07));
        let (ex, ey) = (self.reg16(X_ADDR_ST_H + 4, 0x0f), self.reg16(X_ADDR_ST_H + 6, 0x07));
        if ex <= sx || ey <= sy { return crate::camera::FULL; }
        let f = |a: u32, m: u32| (a as f32 / m as f32).clamp(0.0, 1.0);
        [f(sx, aw), f(sy, ah), f(ex + 1, aw), f(ey + 1, ah)]
    }
    /// What FORMAT_CTRL00 and TIMING_TC_REG21's JPEG bit select; `None` for raw Bayer output.
    pub fn format(&self) -> Option<PixelFormat> {
        if self.reg(TIMING_TC_REG21) & 0x20 != 0 { return Some(PixelFormat::Jpeg); }
        let f = self.reg(FORMAT_CTRL00);
        Some(match f >> 4 {
            0x1 => PixelFormat::Y8,
            0x3 => PixelFormat::Yuv422(match f & 0x0f { 0x1 => YuvOrder::Yvyu, 0x2 | 0xf => YuvOrder::Uyvy, 0x3 => YuvOrder::Vyuy, _ => YuvOrder::Yuyv }),
            0x6 => PixelFormat::Rgb565 { big_endian: f & 0x0f != 0x0f },
            _ => return None,
        })
    }
}

impl I2cDevice for Ov5640 {
    fn start(&mut self, read: bool) -> bool { self.p.start(read); !self.reset && !self.power_down }
    fn write(&mut self, b: u8) -> bool { if let Some(r) = self.p.write(b) { self.write_reg(r, b); } true }
    fn read(&mut self) -> u8 { let r = self.p.read(); self.reg(r) }
}

impl CameraSensor for Ov5640 {
    fn chip(&self) -> &'static str { self.variant.name() }
    fn output(&self) -> Option<Output> {
        if self.reset || self.power_down || self.reg(SYSTEM_CTROL0) & 0x40 != 0 { return None; }
        let (width, height) = self.output_size();
        if width == 0 || height == 0 { return None; }
        let t = self.reg(PRE_ISP_TEST_SETTING_1);
        let pattern = (t & 0x80 != 0).then_some(match t & 3 { 0 => TestPattern::ColorBars, 1 => TestPattern::Noise, 2 => TestPattern::Squares, _ => TestPattern::Solid([0, 0, 0]) });
        Some(Output { width, height, format: self.format()?, vflip: self.reg(TIMING_TC_REG20) & 0x06 != 0, hmirror: self.reg(TIMING_TC_REG21) & 0x06 != 0,
                      pattern, jpeg_quality: quality_from_qs(self.reg(COMPRESSION_CTRL07) & 0x3f), window: self.window() })
    }
    fn set_reset(&mut self, asserted: bool) {
        if self.reset && !asserted { self.defaults(); }
        self.reset = asserted;
    }
    fn set_power_down(&mut self, on: bool) { self.power_down = on; }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::camera::tests::*;
    use crate::camera::{frame, Image};

    /// esp32-camera's `ratio_settings_t` rows: max w/h, start x/y, end x/y, offset x/y, total x/y.
    pub type Ratio = (u32, u32, u32, u32, u32, u32, u32, u32, u32, u32);
    pub const OV5640_4X3: Ratio = (2560, 1920, 0, 0, 2623, 1951, 32, 16, 2844, 1968);
    pub const OV5640_16X9: Ratio = (2560, 1440, 0, 240, 2623, 1711, 32, 16, 2844, 1488);
    pub const OV3660_4X3: Ratio = (2048, 1536, 0, 0, 2079, 1547, 16, 6, 2300, 1564);

    fn w16(c: &mut Ov5640, r: u16, v: u32) { sccb_write16(c, r, (v >> 8) as u8); sccb_write16(c, r + 1, v as u8); }
    fn addr(c: &mut Ov5640, r: u16, x: u32, y: u32) { w16(c, r, x); w16(c, r + 2, y); }

    /// esp32-camera's detect (ov5640.c / ov3660.c `*_detect`), then `reset`: SYSTEM_CTROL0 0x82
    /// and the head of `sensor_default_regs` (soft reset, power down … wake up 0x3008 = 0x02).
    pub fn probe(c: &mut Ov5640, pid: u16) {
        let id = (sccb_read16(c, CHIP_ID_H).unwrap() as u16) << 8 | sccb_read16(c, CHIP_ID_L).unwrap() as u16;
        assert_eq!(id, pid);
        assert!(sccb_write16(c, SYSTEM_CTROL0, 0x82));
        sccb_write16(c, SYSTEM_CTROL0, 0x42);
        sccb_write16(c, 0x3103, 0x13);
        sccb_write16(c, SYSTEM_CTROL0, 0x02);
    }
    /// `set_image_options` (ov5640.c:312, ov3660.c:242).
    pub fn image_options(c: &mut Ov5640, jpeg: bool, binning: bool, vflip: bool, hmirror: bool) {
        let mut r20 = if binning { 0x01 } else { 0x40 };
        let mut r21 = if binning { 0x01 } else { 0 } | if jpeg { 0x20 } else { 0 };
        if vflip { r20 |= 0x06; }
        if hmirror { r21 |= 0x06; }
        sccb_write16(c, TIMING_TC_REG20, r20);
        sccb_write16(c, TIMING_TC_REG21, r21);
    }
    /// `set_framesize` (ov5640.c:381): the address window, the output size, totals, offsets,
    /// the scaler bit, then the image options.
    pub fn set_framesize(c: &mut Ov5640, w: u32, h: u32, r: Ratio, jpeg: bool) {
        let binning = w <= r.0 / 2 && h <= r.1 / 2;
        let scale = !((w == r.0 && h == r.1) || (w == r.0 / 2 && h == r.1 / 2));
        addr(c, X_ADDR_ST_H, r.2, r.3);
        addr(c, X_ADDR_ST_H + 4, r.4, r.5);
        addr(c, X_OUTPUT_SIZE_H, w, h);
        addr(c, 0x380c, r.8, if binning { r.9 / 2 } else { r.9 });
        addr(c, 0x3810, r.6, r.7);
        set_bits16(c, ISP_CONTROL_01, 0, 0x20, if scale { 0x20 } else { 0 });
        image_options(c, jpeg, binning, false, false);
    }
    /// `sensor_fmt_*` (ov5640_settings.h:206-236)
    pub fn set_pixformat(c: &mut Ov5640, mux: u8, ctrl00: u8) { sccb_write16(c, FORMAT_CTRL, mux); sccb_write16(c, FORMAT_CTRL00, ctrl00); }

    #[test]
    fn esp32_camera_brings_up_vga_rgb565_then_jpeg() {
        let mut c = Ov5640::new(Variant::Ov5640);
        probe(&mut c, 0x5640);
        set_framesize(&mut c, 640, 480, OV5640_4X3, false);
        set_pixformat(&mut c, 0x01, 0x61);
        let o = c.output().unwrap();
        assert_eq!((o.width, o.height, o.format, o.hmirror, o.vflip), (640, 480, PixelFormat::Rgb565 { big_endian: true }, false, false));
        assert_eq!(frame(&o, &Image::new(1, 1, vec![255, 0, 0]).unwrap(), 0)[..2], [0xf8, 0x00]);
        // JPEG: the format table, then set_framesize again sets REG21 bit 5; then set_quality
        set_pixformat(&mut c, 0x00, 0x30);
        set_framesize(&mut c, 640, 480, OV5640_4X3, true);
        sccb_write16(&mut c, COMPRESSION_CTRL07, 10);
        let o = c.output().unwrap();
        assert_eq!(o.format, PixelFormat::Jpeg);
        assert_eq!(jpeg_size(&frame(&o, &Image::new(4, 3, vec![90; 36]).unwrap(), 0)), Some((640, 480)));
        // init_status reads these back
        assert_eq!(sccb_read16(&mut c, COMPRESSION_CTRL07), Some(10));
        assert_eq!(sccb_read16(&mut c, ISP_CONTROL_01).map(|v| v & 0x20), Some(0x20), "VGA from 2560x1920 is scaled");
    }

    #[test]
    fn hd_reads_the_middle_band_and_options_flip_it() {
        let mut c = Ov5640::new(Variant::Ov5640);
        probe(&mut c, 0x5640);
        set_framesize(&mut c, 1280, 720, OV5640_16X9, false);
        set_pixformat(&mut c, 0x00, 0x30);
        let o = c.output().unwrap();
        assert_eq!((o.width, o.height, o.format), (1280, 720, PixelFormat::Yuv422(YuvOrder::Yuyv)));
        assert!((o.window[1] - 240.0 / 1952.0).abs() < 1e-4 && (o.window[3] - 1712.0 / 1952.0).abs() < 1e-4);
        image_options(&mut c, false, true, true, true);
        let o = c.output().unwrap();
        assert!(o.vflip && o.hmirror);
        // set_colorbar: write_reg_bits(PRE_ISP_TEST_SETTING_1, TEST_COLOR_BAR = 0xC0)
        set_bits16(&mut c, PRE_ISP_TEST_SETTING_1, 0, 0xc0, 0xc0);
        assert_eq!(c.output().unwrap().pattern, Some(TestPattern::ColorBars));
        set_pixformat(&mut c, 0x00, 0x10);
        assert_eq!(c.output().unwrap().format, PixelFormat::Y8);
        set_pixformat(&mut c, 0x00, 0x3f);
        assert_eq!(c.output().unwrap().format, PixelFormat::Yuv422(YuvOrder::Uyvy), "Linux: 0x3F is UYVY");
    }

    #[test]
    fn soft_reset_and_power_down() {
        let mut c = Ov5640::new(Variant::Ov5640);
        sccb_write16(&mut c, FORMAT_CTRL00, 0x61);
        sccb_write16(&mut c, SYSTEM_CTROL0, 0x82);
        assert_eq!(sccb_read16(&mut c, FORMAT_CTRL00), Some(0x30));
        assert_eq!(sccb_read16(&mut c, SYSTEM_CTROL0), Some(0x02), "the reset bit clears itself");
        sccb_write16(&mut c, SYSTEM_CTROL0, 0x42);
        assert!(c.output().is_none(), "power down");
        sccb_write16(&mut c, SYSTEM_CTROL0, 0x02);
        assert!(c.output().is_some());
        sccb_write16(&mut c, CHIP_ID_H, 0);
        assert_eq!(sccb_read16(&mut c, CHIP_ID_H), Some(0x56), "read-only");
        c.set_power_down(true);
        assert!(!c.start(false));
    }
}
