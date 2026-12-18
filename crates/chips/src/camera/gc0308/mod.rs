//! GalaxyCore GC0308, VGA (640 × 480), SCCB address 0x21. 8-bit registers in pages selected by
//! 0xFE; facts from esp32-camera's `gc0308.c`/`gc0308_regs.h` and esp_cam_sensor's `gc0308`
//! (both pinned in the README). No datasheet is at hand.
//!
//! Modelled:
//! - chip ID: page 0 register 0x00 reads 0x9B, read-only (esp32-camera `gc0308_detect`);
//! - 0xFE: bit 7 software reset (every page back to its defaults), bits 1:0 the page;
//! - page 0: the window ROW/COL_START 0x05..0x08 and WIN_HEIGHT/WIDTH 0x09..0x0C (the drivers
//!   write the size plus 8), CISCTL_MODE1 0x14 (bit 0 mirror, bit 1 flip), OUTPUT_FMT 0x24
//!   (low nibble: 0 UYVY, 2 YUYV, 6 RGB565 big-endian; 0xB1 luma only — esp_cam_sensor's
//!   `GC0308_*_FMT`), OUTPUT_EN 0x25 (0 = no data, esp_cam_sensor `set_stream`), OUT_CTRL 0x2E
//!   bit 0 colour bars;
//! - page 1: subsampling, SUBSAMPLE_EN 0x53 bit 7 with SUBSAMPLE_MODE 0x54 and 0x56/0x57.
//!
//! Guesses (README): power-on values (VGA window, YUYV, output on); that 0x54's nibble N with
//! the nibbles of 0x56/0x57 as further kept positions makes a ratio of kept/N — it fits every
//! entry of esp32-camera's subsample table (1/5 … 4/7 … 1/1) and esp_cam_sensor's 1/2; other
//! OUTPUT_FMT values (3 → YVYU, 7 → RGB565 little-endian, the rest YUYV); a low nibble of 1
//! taken as luma only.
use crate::camera::{CameraSensor, Output, PixelFormat, TestPattern, YuvOrder};
use crate::RegPtr;
use esp_periph::i2c::I2cDevice;

pub const ADDRESS: u8 = 0x21;
pub const PAGE: u8 = 0xfe;
pub const CHIP_ID: u8 = 0x00;
pub const ROW_START_H: u8 = 0x05;
pub const WIN_HEIGHT_H: u8 = 0x09;
pub const CISCTL_MODE1: u8 = 0x14;
pub const OUTPUT_FMT: u8 = 0x24;
pub const OUTPUT_EN: u8 = 0x25;
pub const OUT_CTRL: u8 = 0x2e;
pub const SUBSAMPLE_EN: u8 = 0x53;
pub const SUBSAMPLE_MODE: u8 = 0x54;
pub const SUBSAMPLE_Y0: u8 = 0x56;
/// The pixel array (esp32-camera's FRAMESIZE_VGA maximum).
pub const ARRAY: (u32, u32) = (640, 480);

#[derive(emu_snap::Snap)]
pub struct Gc0308 {
    pub pages: [[u8; 256]; 2],
    pub page: u8,
    p: RegPtr,
    reset: bool,
    power_down: bool,
}

impl Default for Gc0308 { fn default() -> Self { Self::new() } }

impl Gc0308 {
    pub fn new() -> Self {
        let mut c = Gc0308 { pages: [[0; 256]; 2], page: 0, p: RegPtr::default(), reset: false, power_down: false };
        c.defaults();
        c
    }
    fn defaults(&mut self) {
        self.pages = [[0; 256]; 2];
        // 488 × 648: VGA plus the 8 the window always adds
        for (r, v) in [(CHIP_ID, 0x9b), (WIN_HEIGHT_H, 0x01), (0x0a, 0xe8), (0x0b, 0x02), (0x0c, 0x88), (CISCTL_MODE1, 0x10), (OUTPUT_FMT, 0xa2), (OUTPUT_EN, 0x0f)] { self.pages[0][r as usize] = v; }
    }
    fn p0(&self, r: u8) -> u8 { self.pages[0][r as usize] }
    fn p1(&self, r: u8) -> u8 { self.pages[1][r as usize] }
    fn r16(&self, r: u8) -> u32 { (self.p0(r) as u32 & 0x07) << 8 | self.p0(r + 1) as u32 }
    fn read_reg(&self, r: u8) -> u8 { if r == PAGE { self.page } else { self.pages[(self.page & 1) as usize][r as usize] } }
    fn write_reg(&mut self, r: u8, v: u8) {
        match r {
            PAGE => { if v & 0x80 != 0 { self.defaults(); } self.page = v & 0x03; }
            CHIP_ID if self.page & 1 == 0 => {}
            _ => self.pages[(self.page & 1) as usize][r as usize] = v,
        }
    }
    /// Subsampling as kept/N (see the module notes).
    fn ratio(&self) -> (u32, u32) {
        if self.p1(SUBSAMPLE_EN) & 0x80 == 0 { return (1, 1); }
        let n = (self.p1(SUBSAMPLE_MODE) & 0x0f).max(1) as u32;
        let mut kept = 1u32;   // position 0
        for v in [self.p1(SUBSAMPLE_Y0), self.p1(SUBSAMPLE_Y0 + 1)] { for pos in [v >> 4, v & 0x0f] { if pos != 0 && (pos as u32) < n { kept |= 1 << pos; } } }
        (kept.count_ones(), n)
    }
    pub fn output_size(&self) -> (u32, u32) {
        let (wh, ww) = (self.r16(WIN_HEIGHT_H).saturating_sub(8), self.r16(WIN_HEIGHT_H + 2).saturating_sub(8));
        let (k, n) = self.ratio();
        (ww * k / n, wh * k / n)
    }
    fn window(&self) -> [f32; 4] {
        let (row, col) = (self.r16(ROW_START_H), self.r16(ROW_START_H + 2));
        let (wh, ww) = (self.r16(WIN_HEIGHT_H).saturating_sub(8), self.r16(WIN_HEIGHT_H + 2).saturating_sub(8));
        let (aw, ah) = (ARRAY.0 as f32, ARRAY.1 as f32);
        [(col as f32 / aw).min(1.0), (row as f32 / ah).min(1.0), ((col + ww) as f32 / aw).min(1.0), ((row + wh) as f32 / ah).min(1.0)]
    }
    pub fn format(&self) -> PixelFormat {
        let f = self.p0(OUTPUT_FMT);
        match f & 0x0f {
            0x0 => PixelFormat::Yuv422(YuvOrder::Uyvy),
            0x1 => PixelFormat::Y8,
            0x3 => PixelFormat::Yuv422(YuvOrder::Yvyu),
            0x6 => PixelFormat::Rgb565 { big_endian: true },
            0x7 => PixelFormat::Rgb565 { big_endian: false },
            _ => PixelFormat::Yuv422(YuvOrder::Yuyv),
        }
    }
}

impl I2cDevice for Gc0308 {
    fn start(&mut self, read: bool) -> bool { self.p.start(read); !self.reset && !self.power_down }
    fn write(&mut self, b: u8) -> bool { if let Some(r) = self.p.write(b) { self.write_reg(r, b); self.p.ptr = self.p.ptr.wrapping_add(1); } true }
    fn read(&mut self) -> u8 { let v = self.read_reg(self.p.ptr); self.p.ptr = self.p.ptr.wrapping_add(1); v }
}

impl CameraSensor for Gc0308 {
    fn chip(&self) -> &'static str { "GC0308" }
    fn output(&self) -> Option<Output> {
        if self.reset || self.power_down || self.p0(OUTPUT_EN) == 0 { return None; }
        let (width, height) = self.output_size();
        if width == 0 || height == 0 { return None; }
        let m = self.p0(CISCTL_MODE1);
        Some(Output { width, height, format: self.format(), hmirror: m & 1 != 0, vflip: m & 2 != 0,
                      pattern: (self.p0(OUT_CTRL) & 1 != 0).then_some(TestPattern::ColorBars), jpeg_quality: 0, window: self.window() })
    }
    fn set_reset(&mut self, asserted: bool) {
        if self.reset && !asserted { self.defaults(); self.page = 0; }
        self.reset = asserted;
    }
    fn set_power_down(&mut self, on: bool) { self.power_down = on; }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::camera::tests::*;
    use crate::camera::{frame, Image};

    /// esp_camera.c probes 0x21 with ov7725/ov7670 (BANK_SEL 0xFF = 1, PID 0x0A), gc032a (0xF0,
    /// 0xF1) and finally gc0308_detect (gc0308.c:780); then `reset` (gc0308.c:126) writes
    /// RESET_RELATED 0xF0, the default table — of which its page and window lines — and
    /// selects page 0.
    fn probe(c: &mut Gc0308) {
        sccb_write8(c, 0xff, 0x01);
        let pid = sccb_read8(c, 0x0a).unwrap();
        assert!(pid != 0x77 && pid != 0x76, "not taken for an OV7725/OV7670");
        assert_ne!((sccb_read8(c, 0xf1).unwrap() as u16) << 8 | sccb_read8(c, 0xf0).unwrap() as u16, 0x232a, "nor a GC032A");
        sccb_write8(c, PAGE, 0x00);
        assert_eq!(sccb_read8(c, CHIP_ID), Some(0x9b));
        sccb_write8(c, PAGE, 0xf0);
        for (r, v) in [(0xfe, 0x00), (0x09, 0x01), (0x0a, 0xe8), (0x0b, 0x02), (0x0c, 0x88), (0x14, 0x10), (0x24, 0xa2), (0x25, 0x0f), (0x28, 0x00), (0xfe, 0x01), (0x14, 0x44), (0xfe, 0x00)] {
            sccb_write8(c, r, v);
        }
    }
    /// `set_framesize` in the default CONFIG_GC_SENSOR_SUBSAMPLE_MODE (gc0308.c:194-252).
    fn set_framesize(c: &mut Gc0308, w: u32, h: u32) {
        let cfgs: [(u32, u32, [u8; 5]); 8] = [(84, 420, [0x55, 0, 0, 0, 0]), (105, 420, [0x44, 0, 0, 0, 0]), (140, 420, [0x33, 0, 0, 0, 0]), (210, 420, [0x22, 0, 0, 0, 0]),
                                              (240, 420, [0x77, 0x02, 0x46, 0x02, 0x46]), (252, 420, [0x55, 0x02, 0x04, 0x02, 0x04]), (280, 420, [0x33, 0x02, 0x00, 0x02, 0x00]), (420, 420, [0x11, 0, 0, 0, 0])];
        let (mut win_w, mut win_h, mut row_s, mut col_s, mut regs) = (640, 480, (480 - h) / 2, (640 - w) / 2, [0; 5]);
        for (num, den, r) in cfgs {
            if win_w * num / den >= w && win_h * num / den >= h {
                win_w = w * den / num; win_h = h * den / num;
                row_s = (480 - win_h) / 2; col_s = (640 - win_w) / 2; regs = r;
                break;
            }
        }
        for (r, v) in [(0xfe, 0x00), (0x05, row_s >> 8), (0x06, row_s & 0xff), (0x07, col_s >> 8), (0x08, col_s & 0xff),
                       (0x09, (win_h + 8) >> 8), (0x0a, (win_h + 8) & 0xff), (0x0b, (win_w + 8) >> 8), (0x0c, (win_w + 8) & 0xff), (0xfe, 0x01)] {
            sccb_write8(c, r, v as u8);
        }
        set_bits8(c, SUBSAMPLE_EN, 7, 0x01, 1);
        set_bits8(c, 0x55, 0, 0x01, 1);
        for (i, v) in regs.iter().enumerate() { sccb_write8(c, [0x54, 0x56, 0x57, 0x58, 0x59][i], *v); }
        sccb_write8(c, 0xfe, 0x00);
    }

    #[test]
    fn esp32_camera_sizes_come_out_of_the_subsampler() {
        let mut c = Gc0308::new();
        probe(&mut c);
        for (w, h) in [(320, 240), (240, 240), (160, 120), (96, 96), (400, 296), (480, 320), (640, 480), (176, 144)] {
            set_framesize(&mut c, w, h);
            assert_eq!(c.output_size(), (w, h), "{w}x{h}");
        }
    }

    #[test]
    fn formats_flips_and_colour_bars_as_the_setters_write_them() {
        let mut c = Gc0308::new();
        probe(&mut c);
        set_framesize(&mut c, 320, 240);
        // set_pixformat (gc0308.c:149)
        set_bits8(&mut c, OUTPUT_FMT, 0, 0x0f, 6);
        let o = c.output().unwrap();
        assert_eq!((o.width, o.height, o.format), (320, 240, PixelFormat::Rgb565 { big_endian: true }));
        assert_eq!(frame(&o, &Image::new(1, 1, vec![0, 0, 255]).unwrap(), 0)[..2], [0x00, 0x1f]);
        set_bits8(&mut c, OUTPUT_FMT, 0, 0x0f, 2);
        assert_eq!(c.output().unwrap().format, PixelFormat::Yuv422(YuvOrder::Yuyv));
        sccb_write8(&mut c, OUTPUT_FMT, 0xb1);
        assert_eq!(c.output().unwrap().format, PixelFormat::Y8);
        assert_eq!(frame(&c.output().unwrap(), &Image::new(1, 1, vec![0; 3]).unwrap(), 0).len(), 320 * 240);
        sccb_write8(&mut c, OUTPUT_FMT, 0xa0);
        assert_eq!(c.output().unwrap().format, PixelFormat::Yuv422(YuvOrder::Uyvy), "esp_cam_sensor GC0308_YUV422_UYVY_FMT");
        // set_hmirror / set_vflip / set_colorbar (gc0308.c:344-417)
        set_bits8(&mut c, CISCTL_MODE1, 0, 1, 1);
        set_bits8(&mut c, CISCTL_MODE1, 1, 1, 1);
        set_bits8(&mut c, OUT_CTRL, 0, 1, 1);
        let o = c.output().unwrap();
        assert!(o.hmirror && o.vflip && o.pattern == Some(TestPattern::ColorBars));
        // init_status (gc0308.c:610) reads these
        assert_eq!(sccb_read8(&mut c, CISCTL_MODE1).map(|v| v & 3), Some(3));
        // esp_cam_sensor set_stream(0)
        sccb_write8(&mut c, OUTPUT_EN, 0x00);
        assert!(c.output().is_none());
    }

    #[test]
    fn software_reset_and_pages() {
        let mut c = Gc0308::new();
        sccb_write8(&mut c, PAGE, 0x01);
        sccb_write8(&mut c, 0x00, 0x55);
        assert_eq!(sccb_read8(&mut c, 0x00), Some(0x55), "page 1 has its own register 0");
        sccb_write8(&mut c, PAGE, 0x00);
        assert_eq!(sccb_read8(&mut c, 0x00), Some(0x9b));
        sccb_write8(&mut c, OUTPUT_FMT, 0x06);
        sccb_write8(&mut c, PAGE, 0x80);
        assert_eq!(sccb_read8(&mut c, OUTPUT_FMT), Some(0xa2));
        assert_eq!(c.output().unwrap().window, crate::camera::FULL);
    }
}
