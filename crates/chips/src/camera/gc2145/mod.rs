//! GalaxyCore GC2145, 2 MP (1600 × 1200), SCCB address 0x3C. 8-bit registers in pages selected
//! by 0xFE, with 0xF0..0xFF common to every page; facts from esp32-camera's `gc2145.c`, Linux's
//! `gc2145.c` and esp_cam_sensor's `gc2145` (pinned in the README). No datasheet is at hand.
//!
//! Modelled:
//! - chip ID 0xF0/0xF1 = 0x21/0x45, read-only, on every page (esp32-camera reads them without
//!   selecting one); PAD_IO 0xF2 bits 3:0 the DVP outputs (esp_cam_sensor `set_stream`: 0x0F on,
//!   0 off);
//! - 0xFE: bit 7 software reset, bits 1:0 the page;
//! - page 0: the window ROW/COL_START 0x09..0x0C, WIN_HEIGHT/WIDTH 0x0D..0x10 (the drivers write
//!   the height plus 8 and the width plus 16), ANALOG_MODE1 0x17 (bit 0 mirror, bit 1 flip),
//!   OUTPUT_FMT 0x84 bits 4:0 (0 UYVY, 1 VYUY, 2 YUYV, 3 YVYU, 6 RGB565 — Linux
//!   `supported_formats`), BYPASS_MODE 0x89 bit 5 swapping RGB565 to little-endian, the test
//!   pattern DEBUG_MODE2/3 0x8C/0x8D (Linux `gc2145_set_ctrl_test_pattern`), the output window
//!   0x90 (bit 0 crop enable) with OUT_WIN_HEIGHT/WIDTH 0x95..0x98, the subsampler 0x99/0x9B/0x9C.
//!
//! Guesses (README): power-on values (UXGA, YUYV, pads off until a driver turns them on); the
//! subsampler read as for the GC0308 (kept/N, see `camera::gc0308`); other OUTPUT_FMT values
//! taken as YUYV; the colours of the colour-pattern mode, drawn as bars.
use crate::camera::{CameraSensor, Output, PixelFormat, TestPattern, YuvOrder};
use crate::RegPtr;
use esp_periph::i2c::I2cDevice;

pub const ADDRESS: u8 = 0x3c;
pub const CHIP_ID_HIGH: u8 = 0xf0;
pub const CHIP_ID_LOW: u8 = 0xf1;
pub const PAD_IO: u8 = 0xf2;
pub const PAGE: u8 = 0xfe;
pub const ROW_START_H: u8 = 0x09;
pub const WIN_HEIGHT_H: u8 = 0x0d;
pub const ANALOG_MODE1: u8 = 0x17;
pub const OUTPUT_FMT: u8 = 0x84;
pub const BYPASS_MODE: u8 = 0x89;
pub const DEBUG_MODE2: u8 = 0x8c;
pub const DEBUG_MODE3: u8 = 0x8d;
pub const CROP_ENABLE: u8 = 0x90;
pub const OUT_WIN_HEIGHT_H: u8 = 0x95;
pub const SUBSAMPLE: u8 = 0x99;
pub const ARRAY: (u32, u32) = (1600, 1200);

#[derive(emu_snap::Snap)]
pub struct Gc2145 {
    pub pages: [[u8; 256]; 4],
    pub common: [u8; 16],
    pub page: u8,
    p: RegPtr,
    reset: bool,
    power_down: bool,
}

impl Default for Gc2145 { fn default() -> Self { Self::new() } }

impl Gc2145 {
    pub fn new() -> Self {
        let mut c = Gc2145 { pages: [[0; 256]; 4], common: [0; 16], page: 0, p: RegPtr::default(), reset: false, power_down: false };
        c.defaults();
        c
    }
    fn defaults(&mut self) {
        self.pages = [[0; 256]; 4];
        self.common = [0; 16];
        self.common[0] = 0x21; self.common[1] = 0x45;
        // 1208 × 1616: UXGA plus what the window adds; output window UXGA
        for (r, v) in [(WIN_HEIGHT_H, 0x04), (0x0e, 0xb8), (0x0f, 0x06), (0x10, 0x50), (ANALOG_MODE1, 0x14), (OUTPUT_FMT, 0x02), (OUT_WIN_HEIGHT_H, 0x04), (0x96, 0xb0), (0x97, 0x06), (0x98, 0x40), (SUBSAMPLE, 0x11)] {
            self.pages[0][r as usize] = v;
        }
    }
    fn p0(&self, r: u8) -> u8 { self.pages[0][r as usize] }
    fn r16(&self, r: u8) -> u32 { (self.p0(r) as u32 & 0x07) << 8 | self.p0(r + 1) as u32 }
    fn read_reg(&self, r: u8) -> u8 {
        match r { PAGE => self.page, 0xf0.. => self.common[(r - 0xf0) as usize], _ => self.pages[self.page as usize][r as usize] }
    }
    fn write_reg(&mut self, r: u8, v: u8) {
        match r {
            PAGE => { if v & 0x80 != 0 { self.defaults(); } self.page = v & 0x03; }
            CHIP_ID_HIGH | CHIP_ID_LOW => {}
            0xf0.. => self.common[(r - 0xf0) as usize] = v,
            _ => self.pages[self.page as usize][r as usize] = v,
        }
    }
    fn window_size(&self) -> (u32, u32) { (self.r16(WIN_HEIGHT_H + 2).saturating_sub(16), self.r16(WIN_HEIGHT_H).saturating_sub(8)) }
    fn ratio(&self) -> (u32, u32) {
        let n = (self.p0(SUBSAMPLE) & 0x0f).max(1) as u32;
        let mut kept = 1u32;
        for v in [self.p0(0x9b), self.p0(0x9c)] { for pos in [v >> 4, v & 0x0f] { if pos != 0 && (pos as u32) < n { kept |= 1 << pos; } } }
        (kept.count_ones(), n)
    }
    pub fn output_size(&self) -> (u32, u32) {
        if self.p0(CROP_ENABLE) & 1 != 0 { return (self.r16(OUT_WIN_HEIGHT_H + 2), self.r16(OUT_WIN_HEIGHT_H)); }
        let ((w, h), (k, n)) = (self.window_size(), self.ratio());
        (w * k / n, h * k / n)
    }
    fn window(&self) -> [f32; 4] {
        let (row, col) = (self.r16(ROW_START_H), self.r16(ROW_START_H + 2));
        let (w, h) = self.window_size();
        let (aw, ah) = (ARRAY.0 as f32, ARRAY.1 as f32);
        [(col as f32 / aw).min(1.0), (row as f32 / ah).min(1.0), ((col + w) as f32 / aw).min(1.0), ((row + h) as f32 / ah).min(1.0)]
    }
    /// `None` for raw Bayer output (0x17).
    pub fn format(&self) -> Option<PixelFormat> {
        Some(match self.p0(OUTPUT_FMT) & 0x1f {
            0x00 => PixelFormat::Yuv422(YuvOrder::Uyvy),
            0x01 => PixelFormat::Yuv422(YuvOrder::Vyuy),
            0x03 => PixelFormat::Yuv422(YuvOrder::Yvyu),
            0x06 => PixelFormat::Rgb565 { big_endian: self.p0(BYPASS_MODE) & 0x20 == 0 },
            0x17 => return None,
            _ => PixelFormat::Yuv422(YuvOrder::Yuyv),
        })
    }
    fn pattern(&self) -> Option<TestPattern> {
        let m3 = self.p0(DEBUG_MODE3);
        if m3 & 0x08 != 0 {
            let c = match m3 >> 4 { 4 => [255, 255, 255], 8 => [255, 255, 0], 9 => [0, 255, 255], 6 => [0, 255, 0], 10 => [255, 0, 255], 5 => [255, 0, 0], _ => [0, 0, 0] };
            return Some(TestPattern::Solid(c));
        }
        (self.p0(DEBUG_MODE2) & 1 != 0).then_some(TestPattern::ColorBars)
    }
}

impl I2cDevice for Gc2145 {
    fn start(&mut self, read: bool) -> bool { self.p.start(read); !self.reset && !self.power_down }
    fn write(&mut self, b: u8) -> bool { if let Some(r) = self.p.write(b) { self.write_reg(r, b); self.p.ptr = self.p.ptr.wrapping_add(1); } true }
    fn read(&mut self) -> u8 { let v = self.read_reg(self.p.ptr); self.p.ptr = self.p.ptr.wrapping_add(1); v }
}

impl CameraSensor for Gc2145 {
    fn chip(&self) -> &'static str { "GC2145" }
    fn output(&self) -> Option<Output> {
        if self.reset || self.power_down || self.common[(PAD_IO - 0xf0) as usize] & 0x0f == 0 { return None; }
        let (width, height) = self.output_size();
        if width == 0 || height == 0 { return None; }
        let m = self.p0(ANALOG_MODE1);
        Some(Output { width, height, format: self.format()?, hmirror: m & 1 != 0, vflip: m & 2 != 0, pattern: self.pattern(), jpeg_quality: 0, window: self.window() })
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

    /// At 0x3C esp_camera.c first runs the 16-bit OmniVision detects (ov3640/ov3660/ov5640 read
    /// 0x300A/0x300B), which on this 8-bit chip write 0x0A to register 0x30 and read back;
    /// then gc2145_detect reads 0xF1, 0xF0 (gc2145.c:417); `reset` (gc2145.c:129) writes
    /// RESET_RELATED 0xE0 and the head of `gc2145_default_init_regs`.
    fn probe(c: &mut Gc2145) {
        for _ in 0..3 { let h = sccb_read16(c, 0x300a).unwrap(); let l = sccb_read16(c, 0x300b).unwrap(); assert_ne!((h as u16) << 8 | l as u16, 0x5640); }
        let pid = (sccb_read8(c, CHIP_ID_HIGH).unwrap() as u16) << 8 | sccb_read8(c, CHIP_ID_LOW).unwrap() as u16;
        assert_eq!(pid, 0x2145);
        sccb_write8(c, PAGE, 0xe0);
        for (r, v) in [(0xfe, 0xf0), (0xfe, 0xf0), (0xfe, 0xf0), (0xfc, 0x06), (0xf6, 0x00), (0xf7, 0x1d), (0xf8, 0x83), (0xfa, 0x00), (0xf9, 0xfe), (0xfd, 0x00), (0xc2, 0x00), (0xf2, 0x0f),
                       (0xfe, 0x00), (0x17, 0x14), (0x84, 0x02), (0x86, 0x03), (0x89, 0x03), (0x90, 0x01), (0x95, 0x04), (0x96, 0xb0), (0x97, 0x06), (0x98, 0x40)] {
            sccb_write8(c, r, v);
        }
    }
    /// `set_framesize` in CONFIG_GC_SENSOR_SUBSAMPLE_MODE (gc2145.c:196-268).
    fn set_framesize(c: &mut Gc2145, w: u32, h: u32) {
        let cfgs: [(u32, u32, [u8; 9]); 6] = [(140, 420, [0x33, 0, 0, 0, 0, 0, 0, 0, 0]), (210, 420, [0x22, 0, 0, 0, 0, 0, 0, 0, 0]),
            (240, 420, [0x77, 0x02, 0x46, 0x02, 0x46, 0x02, 0x46, 0x02, 0x46]), (252, 420, [0x55, 0x02, 0x04, 0x02, 0x04, 0x02, 0x04, 0x02, 0x04]),
            (280, 420, [0x33, 0x00, 0x02, 0x00, 0x00, 0x00, 0x02, 0x00, 0x00]), (420, 420, [0x11, 0, 0, 0, 0, 0, 0, 0, 0])];
        let (mut win_w, mut win_h, mut row_s, mut col_s, mut regs) = (1600, 1200, (1200 - h) / 2, (1600 - w) / 2, [0; 9]);
        for (num, den, r) in cfgs.iter().skip(if w >= 320 && h >= 240 { 1 } else { 0 }) {
            if win_w * num / den >= w && win_h * num / den >= h {
                win_w = w * den / num; win_h = h * den / num;
                row_s = (1200 - win_h) / 2; col_s = (1600 - win_w) / 2; regs = *r;
                break;
            }
        }
        for (r, v) in [(0xfe, 0), (0x90, 1), (0x09, row_s >> 8), (0x0a, row_s & 0xff), (0x0b, col_s >> 8), (0x0c, col_s & 0xff),
                       (0x0d, (win_h + 8) >> 8), (0x0e, (win_h + 8) & 0xff), (0x0f, (win_w + 16) >> 8), (0x10, (win_w + 16) & 0xff)] { sccb_write8(c, r, v as u8); }
        for (i, v) in regs.iter().enumerate() { sccb_write8(c, [0x99, 0x9b, 0x9c, 0x9d, 0x9e, 0x9f, 0xa0, 0xa1, 0xa2][i], *v); }
        for (r, v) in [(0x95, h >> 8), (0x96, h & 0xff), (0x97, w >> 8), (0x98, w & 0xff)] { sccb_write8(c, r, v as u8); }
    }

    #[test]
    fn esp32_camera_brings_up_qvga_rgb565() {
        let mut c = Gc2145::new();
        assert!(c.output().is_none(), "the pads are off until a driver turns them on");
        probe(&mut c);
        set_framesize(&mut c, 320, 240);
        // set_pixformat (gc2145.c:154)
        sccb_write8(&mut c, PAGE, 0x00);
        set_bits8(&mut c, OUTPUT_FMT, 0, 0x1f, 6);
        let o = c.output().unwrap();
        assert_eq!((o.width, o.height, o.format), (320, 240, PixelFormat::Rgb565 { big_endian: true }));
        assert_eq!(frame(&o, &Image::new(1, 1, vec![0, 255, 0]).unwrap(), 0).len(), 320 * 240 * 2);
        // init_status (gc2145.c) reads ANALOG_MODE1; set_hmirror / set_vflip
        set_bits8(&mut c, ANALOG_MODE1, 0, 1, 1);
        set_bits8(&mut c, ANALOG_MODE1, 1, 1, 1);
        assert!(c.output().unwrap().hmirror && c.output().unwrap().vflip);
        assert_eq!(sccb_read8(&mut c, ANALOG_MODE1), Some(0x17));
    }

    #[test]
    fn subsampled_window_covers_the_array_and_formats_follow_linux() {
        let mut c = Gc2145::new();
        probe(&mut c);
        set_framesize(&mut c, 800, 600);
        assert_eq!(c.output_size(), (800, 600));
        assert_eq!(c.window_size(), (1600, 1200), "1/2 from the full array");
        sccb_write8(&mut c, CROP_ENABLE, 0);
        assert_eq!(c.output_size(), (800, 600), "the subsampler gives the same size");
        for (v, f) in [(0x00, PixelFormat::Yuv422(YuvOrder::Uyvy)), (0x01, PixelFormat::Yuv422(YuvOrder::Vyuy)), (0x02, PixelFormat::Yuv422(YuvOrder::Yuyv)), (0x03, PixelFormat::Yuv422(YuvOrder::Yvyu))] {
            sccb_write8(&mut c, OUTPUT_FMT, v);
            assert_eq!(c.output().unwrap().format, f);
        }
        sccb_write8(&mut c, OUTPUT_FMT, 0x06);
        set_bits8(&mut c, BYPASS_MODE, 5, 1, 1);
        assert_eq!(c.output().unwrap().format, PixelFormat::Rgb565 { big_endian: false });
        // Linux test patterns: colour patterns, then uniform red
        sccb_write8(&mut c, DEBUG_MODE2, 0x09);
        assert_eq!(c.output().unwrap().pattern, Some(TestPattern::ColorBars));
        sccb_write8(&mut c, DEBUG_MODE3, 0x08 | (5 << 4));
        assert_eq!(c.output().unwrap().pattern, Some(TestPattern::Solid([255, 0, 0])));
        // esp_cam_sensor set_stream(0)
        sccb_write8(&mut c, PAD_IO, 0);
        assert!(c.output().is_none());
        assert_eq!(sccb_read8(&mut c, CHIP_ID_HIGH), Some(0x21));
    }
}
