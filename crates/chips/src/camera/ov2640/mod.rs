//! OmniVision OV2640, 2 MP with a JPEG compressor, SCCB address 0x30. Two banks of 8-bit
//! registers behind BANK_SEL (0xFF): the sensor bank (1) and the DSP bank (0). Register names
//! and fields are those of esp32-camera's `sensors/private_include/ov2640_regs.h` and Linux's
//! `drivers/media/i2c/ov2640.c` (both pinned in the README); no datasheet is at hand.
//!
//! Modelled:
//! - identification in the sensor bank: PID 0x0A = 0x26, VER 0x0B = 0x42, MIDH/MIDL 0x1C/0x1D =
//!   0x7F/0xA2 (Linux `PID_OV2640` 0x2642, `MANUFACTURER_ID` 0x7FA2);
//! - COM7 (sensor 0x12): SRST (bit 7) puts both banks back to their defaults, the resolution
//!   (bits 6:4 — UXGA 0x00, SVGA 0x40, CIF 0x20) the window is measured in, the colour bar
//!   (bit 1); REG04 (sensor 0x04): HFLIP bit 7, VFLIP bit 6; COM2 (sensor 0x09) bit 4 soft sleep;
//! - the DSP bank: IMAGE_MODE (0xDA) — JPEG bit 4, Y8 bit 6, RGB565 bit 3 (else YUV 4:2:2),
//!   LBYTE_FIRST bit 0 swapping the bytes (UYVY, RGB565 little-endian); the output size
//!   ZMOW/ZMOH/ZMHH (0x5A..0x5C, in units of 4 pixels); the window HSIZE/VSIZE/XOFFL/YOFFL/VHYX/
//!   TEST (0x51..0x57) in units of the COM7 resolution; QS (0x44), the JPEG quantisation scale.
//!
//! Guesses (listed in the README): the power-on values of the registers other than the IDs
//! (output UXGA YUYV, QS 12, REG04 0x28 as esp32-camera's `REG04_DEFAULT`); that SRST resets the
//! DSP bank too; the colour-bar layout; how QS maps to JPEG quality.
use crate::camera::{quality_from_qs, CameraSensor, Output, PixelFormat, TestPattern, YuvOrder};
use crate::RegPtr;
use esp_periph::i2c::I2cDevice;

pub const ADDRESS: u8 = 0x30;
pub const BANK_SEL: u8 = 0xff;
// DSP bank
pub const R_BYPASS: u8 = 0x05;
pub const QS: u8 = 0x44;
pub const HSIZE: u8 = 0x51;
pub const VSIZE: u8 = 0x52;
pub const XOFFL: u8 = 0x53;
pub const YOFFL: u8 = 0x54;
pub const VHYX: u8 = 0x55;
pub const TEST: u8 = 0x57;
pub const ZMOW: u8 = 0x5a;
pub const ZMOH: u8 = 0x5b;
pub const ZMHH: u8 = 0x5c;
pub const IMAGE_MODE: u8 = 0xda;
pub const RESET: u8 = 0xe0;
// sensor bank
pub const REG04: u8 = 0x04;
pub const COM2: u8 = 0x09;
pub const PID: u8 = 0x0a;
pub const VER: u8 = 0x0b;
pub const COM7: u8 = 0x12;
pub const MIDH: u8 = 0x1c;
pub const MIDL: u8 = 0x1d;

#[derive(emu_snap::Snap)]
pub struct Ov2640 {
    pub dsp: [u8; 256],
    pub sensor: [u8; 256],
    pub bank: u8,
    p: RegPtr,
    reset: bool,
    power_down: bool,
    pub writes: u64,
}

impl Default for Ov2640 { fn default() -> Self { Self::new() } }

impl Ov2640 {
    pub fn new() -> Self {
        let mut c = Ov2640 { dsp: [0; 256], sensor: [0; 256], bank: 0, p: RegPtr::default(), reset: false, power_down: false, writes: 0 };
        c.defaults();
        c
    }
    fn defaults(&mut self) {
        self.dsp = [0; 256];
        self.sensor = [0; 256];
        // output UXGA: 1600 / 4 = 0x190, 1200 / 4 = 0x12C; window UXGA from 0, 0 (guess)
        for (r, v) in [(ZMOW, 0x90), (ZMOH, 0x2c), (ZMHH, 0x05), (HSIZE, 0x90), (VSIZE, 0x2c), (VHYX, 0x88), (QS, 0x0c), (IMAGE_MODE, 0x00)] { self.dsp[r as usize] = v; }
        for (r, v) in [(PID, 0x26), (VER, 0x42), (MIDH, 0x7f), (MIDL, 0xa2), (REG04, 0x28), (COM7, 0x00)] { self.sensor[r as usize] = v; }
    }
    fn regs(&mut self) -> &mut [u8; 256] { if self.bank & 1 != 0 { &mut self.sensor } else { &mut self.dsp } }
    fn read_reg(&mut self, r: u8) -> u8 { if r == BANK_SEL { self.bank } else { self.regs()[r as usize] } }
    fn write_reg(&mut self, r: u8, v: u8) {
        self.writes += 1;
        if r == BANK_SEL { self.bank = v; return; }
        match (self.bank & 1, r) {
            (1, PID | VER | MIDH | MIDL) => {}
            (1, COM7) if v & 0x80 != 0 => { let bank = self.bank; self.defaults(); self.bank = bank; self.sensor[COM7 as usize] = v & 0x7f; }
            _ => self.regs()[r as usize] = v,
        }
    }

    /// The resolution COM7 selects, which the window registers are measured in.
    fn mode_size(&self) -> (f32, f32) {
        match self.sensor[COM7 as usize] & 0x70 { 0x40 => (800.0, 600.0), 0x20 => (400.0, 300.0), _ => (1600.0, 1200.0) }
    }
    pub fn output_size(&self) -> (u32, u32) {
        let d = &self.dsp;
        let w = (d[ZMOW as usize] as u32 | ((d[ZMHH as usize] as u32 & 3) << 8)) * 4;
        let h = (d[ZMOH as usize] as u32 | (((d[ZMHH as usize] as u32 >> 2) & 1) << 8)) * 4;
        (w, h)
    }
    fn window(&self) -> [f32; 4] {
        let d = &self.dsp;
        let vhyx = d[VHYX as usize] as u32;
        let hsize = (d[HSIZE as usize] as u32 | ((vhyx >> 3) & 1) << 8 | ((d[TEST as usize] as u32 >> 7) & 1) << 9) * 4;
        let vsize = (d[VSIZE as usize] as u32 | ((vhyx >> 7) & 1) << 8) * 4;
        let xoff = d[XOFFL as usize] as u32 | (vhyx & 7) << 8;
        let yoff = d[YOFFL as usize] as u32 | ((vhyx >> 4) & 7) << 8;
        let (mw, mh) = self.mode_size();
        let f = |a: u32, m: f32| (a as f32 / m).clamp(0.0, 1.0);
        let w = [f(xoff, mw), f(yoff, mh), f(xoff + hsize, mw), f(yoff + vsize, mh)];
        if w[2] > w[0] && w[3] > w[1] { w } else { crate::camera::FULL }
    }
    pub fn format(&self) -> PixelFormat {
        let m = self.dsp[IMAGE_MODE as usize];
        let swap = m & 0x01 != 0;
        if m & 0x10 != 0 { PixelFormat::Jpeg }
        else if m & 0x40 != 0 { PixelFormat::Y8 }
        else if m & 0x08 != 0 { PixelFormat::Rgb565 { big_endian: !swap } }
        else { PixelFormat::Yuv422(if swap { YuvOrder::Uyvy } else { YuvOrder::Yuyv }) }
    }
}

impl I2cDevice for Ov2640 {
    fn start(&mut self, read: bool) -> bool { self.p.start(read); !self.reset && !self.power_down }
    fn write(&mut self, b: u8) -> bool {
        if let Some(r) = self.p.write(b) { self.write_reg(r, b); self.p.ptr = self.p.ptr.wrapping_add(1); }
        true
    }
    fn read(&mut self) -> u8 { let v = self.read_reg(self.p.ptr); self.p.ptr = self.p.ptr.wrapping_add(1); v }
}

impl CameraSensor for Ov2640 {
    fn chip(&self) -> &'static str { "OV2640" }
    fn output(&self) -> Option<Output> {
        if self.reset || self.power_down || self.sensor[COM2 as usize] & 0x10 != 0 { return None; }
        let (width, height) = self.output_size();
        if width == 0 || height == 0 { return None; }
        let r4 = self.sensor[REG04 as usize];
        Some(Output { width, height, format: self.format(), hmirror: r4 & 0x80 != 0, vflip: r4 & 0x40 != 0,
                      pattern: (self.sensor[COM7 as usize] & 0x02 != 0).then_some(TestPattern::ColorBars),
                      jpeg_quality: quality_from_qs(self.dsp[QS as usize]), window: self.window() })
    }
    fn set_reset(&mut self, asserted: bool) {
        if self.reset && !asserted { self.defaults(); self.bank = 0; }
        self.reset = asserted;
    }
    fn set_power_down(&mut self, on: bool) { self.power_down = on; }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::camera::tests::*;
    use crate::camera::{frame, Image, FULL};

    /// esp32-camera keeps the selected bank in a static and skips BANK_SEL writes that would not
    /// change it (`set_bank`, ov2640.c:28); this replays its register traffic with that cache.
    struct Driver<'a> { c: &'a mut Ov2640, bank: Option<u8> }
    impl Driver<'_> {
        fn bank(&mut self, b: u8) { if self.bank != Some(b) { self.bank = Some(b); assert!(sccb_write8(self.c, BANK_SEL, b)); } }
        fn write(&mut self, b: u8, r: u8, v: u8) { self.bank(b); assert!(sccb_write8(self.c, r, v)); }
        fn read(&mut self, b: u8, r: u8) -> u8 { self.bank(b); sccb_read8(self.c, r).unwrap() }
        fn bits(&mut self, b: u8, r: u8, mask: u8, on: bool) { self.bank(b); set_bits8(self.c, r, 0, mask, if on { mask } else { 0 }); }
        /// `write_regs` (ov2640.c:38): BANK_SEL entries go through the cache.
        fn table(&mut self, t: &[(u8, u8)]) { for &(r, v) in t { if r == BANK_SEL { self.bank(v) } else { assert!(sccb_write8(self.c, r, v)); } } }
    }
    const DSP: u8 = 0;
    const SENSOR: u8 = 1;

    /// `set_window` (ov2640.c:137) for `mode` (0 CIF, 1 SVGA, 2 UXGA), as `set_framesize`
    /// (ov2640.c:211) calls it, followed by `set_pixformat` for the format in effect.
    fn set_framesize(d: &mut Driver, w: u32, h: u32, ratio: (u32, u32, u32, u32), format: &[(u8, u8)]) {
        let (mut ox, mut oy, mut mx, mut my) = ratio;
        let mode = if w <= 400 && h <= 296 { ox /= 4; oy /= 4; mx /= 4; my = (my / 4).min(296); 0 }
                   else if w <= 800 && h <= 600 { ox /= 2; oy /= 2; mx /= 2; my /= 2; 1 } else { 2 };
        let (mx, my, w, h) = (mx / 4, my / 4, w / 4, h / 4);
        d.write(DSP, R_BYPASS, 0x01);
        d.table(&[(BANK_SEL, SENSOR), (COM7, [0x20, 0x40, 0x00][mode])]);
        d.table(&[(BANK_SEL, DSP), (HSIZE, mx as u8), (VSIZE, my as u8), (XOFFL, ox as u8), (YOFFL, oy as u8),
                  (VHYX, (((my >> 1) & 0x80) | ((oy >> 4) & 0x70) | ((mx >> 5) & 0x08) | ((ox >> 8) & 0x07)) as u8),
                  (TEST, ((mx >> 2) & 0x80) as u8), (ZMOW, w as u8), (ZMOH, h as u8), (ZMHH, (((h >> 6) & 0x04) | ((w >> 8) & 0x03)) as u8)]);
        d.write(SENSOR, 0x11, 0x00);                       // CLKRC
        d.write(DSP, 0xd3, 0x08);                          // R_DVP_SP
        d.write(DSP, R_BYPASS, 0x00);
        d.table(format);
    }
    // ov2640_settings.h: ov2640_settings_jpeg3 / _yuv422 / _rgb565 (the IMAGE_MODE lines)
    const JPEG: &[(u8, u8)] = &[(BANK_SEL, DSP), (RESET, 0x14), (IMAGE_MODE, 0x12), (0xd7, 0x03), (0xe1, 0x77), (RESET, 0x00)];
    const YUV422: &[(u8, u8)] = &[(BANK_SEL, DSP), (RESET, 0x04), (IMAGE_MODE, 0x00), (0xd7, 0x01), (0xe1, 0x67), (RESET, 0x00)];
    const RGB565: &[(u8, u8)] = &[(BANK_SEL, DSP), (RESET, 0x04), (IMAGE_MODE, 0x08), (0xd7, 0x03), (0xe1, 0x77), (RESET, 0x00)];

    /// esp_camera.c camera_probe → esp32_camera_ov2640_detect (ov2640.c:548), then `reset`
    /// (ov2640.c:101): COM7 SRST and the CIF table, of which the lines that matter here.
    fn probe(c: &mut Ov2640) -> Driver<'_> {
        assert!(sccb_write8(c, 0xff, 0x01));
        assert_eq!(sccb_read8(c, PID), Some(0x26), "OV2640_PID");
        assert_eq!((sccb_read8(c, VER), sccb_read8(c, MIDL), sccb_read8(c, MIDH)), (Some(0x42), Some(0xa2), Some(0x7f)));
        let mut d = Driver { c, bank: Some(SENSOR) };
        d.write(SENSOR, COM7, 0x80);
        d.table(&[(BANK_SEL, DSP), (0x2c, 0xff), (BANK_SEL, SENSOR), (0x11, 0x01), (REG04, 0x28), (COM7, 0x20), (BANK_SEL, DSP), (IMAGE_MODE, 0x00), (RESET, 0x00), (R_BYPASS, 0x00)]);
        d
    }

    #[test]
    fn esp32_camera_brings_up_qvga_jpeg() {
        let mut c = Ov2640::new();
        let mut d = probe(&mut c);
        // esp_camera_init: set_framesize(QVGA, 4:3 ratio {0, 0, 1600, 1200}) with the JPEG format already chosen
        set_framesize(&mut d, 320, 240, (0, 0, 1600, 1200), JPEG);
        d.table(JPEG);
        d.write(DSP, QS, 12);                              // set_quality(config->jpeg_quality = 12)
        // init_status (ov2640.c:506) reads back what it reports
        assert_eq!(d.read(DSP, QS), 12);
        assert_eq!((d.read(SENSOR, REG04) >> 7) & 1, 0, "hmirror");
        assert_eq!((d.read(SENSOR, COM7) >> 1) & 1, 0, "colorbar");
        let o = c.output().unwrap();
        assert_eq!((o.width, o.height, o.format), (320, 240, PixelFormat::Jpeg));
        assert_eq!(o.window[..3], FULL[..3], "the CIF window is 400 wide from 0, 0");
        assert!((o.window[3] - 296.0 / 300.0).abs() < 1e-4, "and 296 of 300 lines high (max_y capped at 296)");
        let j = frame(&o, &Image::new(4, 3, vec![128; 36]).unwrap(), 0);
        assert_eq!(jpeg_size(&j), Some((320, 240)));
    }

    #[test]
    fn formats_flips_and_colour_bar_as_the_setters_write_them() {
        let mut c = Ov2640::new();
        let mut d = probe(&mut c);
        set_framesize(&mut d, 800, 600, (0, 0, 1600, 1200), RGB565);
        assert_eq!(d.c.output().unwrap().format, PixelFormat::Rgb565 { big_endian: true });
        assert_eq!((d.c.output().unwrap().width, d.c.output().unwrap().height), (800, 600));
        d.table(YUV422);
        assert_eq!(d.c.output().unwrap().format, PixelFormat::Yuv422(YuvOrder::Yuyv));
        // set_hmirror / set_vflip / set_colorbar (ov2640.c:382-412)
        d.bits(SENSOR, REG04, 0x80, true);
        d.bits(SENSOR, REG04, 0x10, true);
        d.bits(SENSOR, REG04, 0x40, true);
        d.bits(SENSOR, COM7, 0x02, true);
        let o = d.c.output().unwrap();
        assert!(o.hmirror && o.vflip);
        assert_eq!(o.pattern, Some(TestPattern::ColorBars));
        // 16:9 HD from the ratio table {0, 150, 1600, 900}: the window is the middle of the array
        d.bits(SENSOR, COM7, 0x02, false);
        set_framesize(&mut d, 1280, 720, (0, 150, 1600, 900), YUV422);
        let o = d.c.output().unwrap();
        assert_eq!((o.width, o.height), (1280, 720));
        assert!((o.window[1] - 0.125).abs() < 1e-3 && (o.window[3] - 0.875).abs() < 1e-3, "{:?}", o.window);
    }

    #[test]
    fn soft_reset_restores_the_defaults_and_reset_pin_silences_it() {
        let mut c = Ov2640::new();
        let mut d = probe(&mut c);
        d.write(DSP, QS, 40);
        d.write(SENSOR, COM7, 0x80);
        assert_eq!(d.read(DSP, QS), 0x0c);
        c.set_reset(true);
        assert!(!c.start(false) && c.output().is_none());
        c.set_reset(false);
        assert!(c.output().is_some());
        // soft sleep: COM2 bit 4
        sccb_write8(&mut c, BANK_SEL, 1);
        sccb_write8(&mut c, COM2, 0x10);
        assert!(c.output().is_none());
    }
}
