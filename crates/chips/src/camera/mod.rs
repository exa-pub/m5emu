//! Camera sensors on a DVP (parallel) port or MIPI-CSI. Each chip is an SCCB register file — SCCB is I2C as
//! far as the bus goes — in which a driver configures the picture: its size, pixel format,
//! mirror and flip, a test pattern, the JPEG quality. Each implements `CameraSensor`, which tells
//! the board what the sensor streams now; the generic board offers web controls for any of them.
//!
//! What is in front of the lens is a `CameraSource` the host chooses: a test card, a still
//! picture, or frames pushed from the page (a webcam). `frame` turns the scene into the bytes
//! the sensor puts on the bus for one frame in the format it is configured for: RGB565, YUV 4:2:2
//! in any of its byte orders, luma only, JPEG for the sensors with a compressor, or RAW Bayer
//! for the MIPI sensors (a byte a pixel for RAW8, two little-endian bytes for RAW10/12: what the
//! SoC's CSI receiver hands its ISP, not the packed bytes on the lanes).
//!
//! Not modelled, for every sensor here: exposure, gain, white balance and the colour pipeline
//! (brightness, contrast, saturation, special effects, lens correction) — those registers are
//! stored and read back but do not change the picture; the pixel clock and frame rate (the SoC
//! paces frames); the sensor's need for XCLK before it answers on SCCB.
pub mod gc0308;
pub mod gc2145;
pub mod ov02c10;
pub mod ov2640;
pub mod ov3660;
pub mod ov5640;
pub mod sc101iot;
pub mod sc2336;

/// An RGB picture, 8 bits a channel, row by row from the top left.
#[derive(Clone, Debug, PartialEq, Eq, emu_snap::Snap)]
pub struct Image { pub width: u32, pub height: u32, pub rgb: Vec<u8> }

impl Image {
    /// `None` unless `rgb` holds exactly `width` × `height` pixels and the size is not zero.
    pub fn new(width: u32, height: u32, rgb: Vec<u8>) -> Option<Image> {
        (width > 0 && height > 0 && rgb.len() as u64 == width as u64 * height as u64 * 3).then_some(Image { width, height, rgb })
    }
    /// From RGBA pixels (what a canvas on the page holds); alpha is dropped.
    pub fn from_rgba(width: u32, height: u32, rgba: &[u8]) -> Option<Image> {
        if rgba.len() as u64 != width as u64 * height as u64 * 4 { return None; }
        Image::new(width, height, rgba.as_chunks::<4>().0.iter().flat_map(|p| [p[0], p[1], p[2]]).collect())
    }
    pub fn pixel(&self, x: u32, y: u32) -> [u8; 3] {
        let o = ((y.min(self.height - 1) as usize * self.width as usize) + x.min(self.width - 1) as usize) * 3;
        [self.rgb[o], self.rgb[o + 1], self.rgb[o + 2]]
    }
}

/// The order of the bytes of a pair of YUV 4:2:2 pixels on the bus.
#[derive(Clone, Copy, Debug, PartialEq, Eq, emu_snap::Snap)]
pub enum YuvOrder { Yuyv, Yvyu, Uyvy, Vyuy }

#[derive(Clone, Copy, Debug, PartialEq, Eq, emu_snap::Snap)]
pub enum PixelFormat {
    /// 5-6-5 bits, the byte with red first when `big_endian`
    Rgb565 { big_endian: bool },
    Yuv422(YuvOrder),
    /// luma only, one byte a pixel
    Y8,
    /// a baseline JPEG stream, SOI to EOI
    Jpeg,
    /// RAW Bayer pixels of `bits` bits in the colour order of the first 2 × 2 cell
    Raw { bits: u8, order: Bayer },
}

/// The colours of a Bayer cell, row by row.
#[derive(Clone, Copy, Debug, PartialEq, Eq, emu_snap::Snap)]
pub enum Bayer { Bggr, Gbrg, Grbg, Rggb }
impl Bayer {
    /// The channel (0 red, 1 green, 2 blue) of the pixel at (x, y).
    pub fn channel(self, x: u32, y: u32) -> usize {
        let (r, b) = match self { Bayer::Bggr => ((1, 1), (0, 0)), Bayer::Gbrg => ((0, 1), (1, 0)), Bayer::Grbg => ((1, 0), (0, 1)), Bayer::Rggb => ((0, 0), (1, 1)) };
        let c = (x & 1, y & 1);
        if c == r { 0 } else if c == b { 2 } else { 1 }
    }
}
impl PixelFormat {
    pub fn name(&self) -> &'static str {
        match self {
            PixelFormat::Rgb565 { big_endian: true } => "rgb565",
            PixelFormat::Rgb565 { big_endian: false } => "rgb565le",
            PixelFormat::Yuv422(YuvOrder::Yuyv) => "yuyv",
            PixelFormat::Yuv422(YuvOrder::Yvyu) => "yvyu",
            PixelFormat::Yuv422(YuvOrder::Uyvy) => "uyvy",
            PixelFormat::Yuv422(YuvOrder::Vyuy) => "vyuy",
            PixelFormat::Y8 => "y8",
            PixelFormat::Jpeg => "jpeg",
            PixelFormat::Raw { bits: 8, .. } => "raw8",
            PixelFormat::Raw { bits: 10, .. } => "raw10",
            PixelFormat::Raw { .. } => "raw12",
        }
    }
}

/// A picture the sensor makes itself instead of reading the pixel array.
#[derive(Clone, Copy, Debug, PartialEq, Eq, emu_snap::Snap)]
pub enum TestPattern {
    /// eight vertical bars: white, yellow, cyan, green, magenta, red, blue, black
    ColorBars,
    /// a checkerboard of black and white squares
    Squares,
    /// one colour over the whole frame
    Solid([u8; 3]),
    /// pseudo-random pixels
    Noise,
}

/// What a sensor streams, as its registers say.
#[derive(Clone, Copy, Debug, PartialEq, emu_snap::Snap)]
pub struct Output {
    pub width: u32,
    pub height: u32,
    pub format: PixelFormat,
    pub hmirror: bool,
    pub vflip: bool,
    pub pattern: Option<TestPattern>,
    /// quality 1..=100 of the encoder that stands in for the sensor's JPEG compressor
    pub jpeg_quality: u8,
    /// the part of the pixel array read out, as fractions of it: [left, top, right, bottom]
    pub window: [f32; 4],
}
/// The largest side of a frame any sensor model streams (the OV5640's array is 2592 × 1944).
pub const MAX_SIDE: u32 = 4096;
/// The whole pixel array.
pub const FULL: [f32; 4] = [0.0, 0.0, 1.0, 1.0];

/// The host-facing side of a camera sensor.
pub trait CameraSensor: emu_snap::Snap {
    fn chip(&self) -> &'static str;
    /// What the sensor streams now; `None` while it is powered down, held in reset, or its
    /// output is switched off.
    fn output(&self) -> Option<Output>;
    /// RESETB (active low) is asserted.
    fn set_reset(&mut self, asserted: bool);
    /// PWDN (active high on every sensor here) is asserted.
    fn set_power_down(&mut self, on: bool);
}
emu_snap::snap_dyn!(dyn CameraSensor, dyn CameraSensor + Send);

/// What is in front of the lens.
pub trait CameraSource: emu_snap::Snap {
    /// `test`, `image`, `live`: what the page shows as the source
    fn name(&self) -> &'static str;
    /// The scene and a counter that changes whenever it does.
    fn scene(&self) -> (&Image, u64);
}
emu_snap::snap_dyn!(dyn CameraSource, dyn CameraSource + Send);

/// A test card: colour bars over a grey ramp, a frame of alternating squares and a centre
/// circle, so that size, crop, mirror and flip can be told by looking.
#[derive(emu_snap::Snap)]
pub struct TestCard { image: Image }
impl Default for TestCard { fn default() -> Self { Self::new() } }
impl TestCard {
    pub const WIDTH: u32 = 640;
    pub const HEIGHT: u32 = 480;
    pub fn new() -> TestCard {
        let (w, h) = (Self::WIDTH, Self::HEIGHT);
        let mut rgb = Vec::with_capacity((w * h * 3) as usize);
        for y in 0..h {
            for x in 0..w {
                let border = x < 32 || y < 32 || x >= w - 32 || y >= h - 32;
                let (dx, dy) = (x as i32 - w as i32 / 2, y as i32 - h as i32 / 2);
                let ring = (dx * dx + dy * dy - 120 * 120).abs() < 2 * 120 * 3;
                let c = if border {
                    if ((x / 32) + (y / 32)) % 2 == 0 { [255, 255, 255] } else { [0, 0, 0] }
                } else if ring {
                    [255, 255, 255]
                } else if y < h * 2 / 3 {
                    BARS[((x - 32) * 8 / (w - 64)).min(7) as usize]
                } else {
                    let v = ((x - 32) * 255 / (w - 65)) as u8;
                    [v, v, v]
                };
                // the top left corner is marked red so that mirror and flip show
                let c = if (32..96).contains(&x) && (32..96).contains(&y) { [255, 0, 0] } else { c };
                rgb.extend_from_slice(&c);
            }
        }
        TestCard { image: Image { width: w, height: h, rgb } }
    }
}
impl CameraSource for TestCard {
    fn name(&self) -> &'static str { "test" }
    fn scene(&self) -> (&Image, u64) { (&self.image, 0) }
}

/// A picture from the host: a still image, or the latest of the frames a page pushes.
#[derive(emu_snap::Snap)]
pub struct Picture { image: Image, version: u64, live: bool }
impl Picture {
    pub fn still(image: Image) -> Picture { Picture { image, version: 1, live: false } }
    pub fn live(image: Image) -> Picture { Picture { image, version: 1, live: true } }
    /// The next frame of a live source.
    pub fn replace(&mut self, image: Image) { self.image = image; self.version += 1; }
    pub fn is_live(&self) -> bool { self.live }
}
impl CameraSource for Picture {
    fn name(&self) -> &'static str { if self.live { "live" } else { "image" } }
    fn scene(&self) -> (&Image, u64) { (&self.image, self.version) }
}

const BARS: [[u8; 3]; 8] = [[255, 255, 255], [255, 255, 0], [0, 255, 255], [0, 255, 0], [255, 0, 255], [255, 0, 0], [0, 0, 255], [0, 0, 0]];

/// The picture the sensor reads out, before formatting: the window of the scene (the scene is
/// stretched over the pixel array), mirrored and flipped as asked, or the test pattern.
pub fn render(out: &Output, scene: &Image, seq: u64) -> Image {
    // no sensor here has an array wider or taller than MAX_SIDE: a size beyond it is a model's
    // error, not a frame to allocate
    let (w, h) = (out.width.clamp(1, MAX_SIDE), out.height.clamp(1, MAX_SIDE));
    let mut rgb = Vec::with_capacity((w * h * 3) as usize);
    let [x0, y0, x1, y1] = out.window;
    let mut noise = 0x2545_f491_4f6c_dd1du64 ^ seq.wrapping_mul(0x9e37_79b9_7f4a_7c15);
    for y in 0..h {
        for x in 0..w {
            let c = match out.pattern {
                Some(TestPattern::ColorBars) => BARS[(x * 8 / w).min(7) as usize],
                Some(TestPattern::Squares) => if ((x * 8 / w) + (y * 8 / h)) % 2 == 0 { [255, 255, 255] } else { [0, 0, 0] },
                Some(TestPattern::Solid(c)) => c,
                Some(TestPattern::Noise) => { noise ^= noise << 13; noise ^= noise >> 7; noise ^= noise << 17; let v = noise.to_le_bytes(); [v[0], v[1], v[2]] }
                None => {
                    let sx = if out.hmirror { w - 1 - x } else { x };
                    let sy = if out.vflip { h - 1 - y } else { y };
                    let fx = x0 + (x1 - x0) * ((sx as f32 + 0.5) / w as f32);
                    let fy = y0 + (y1 - y0) * ((sy as f32 + 0.5) / h as f32);
                    scene.pixel((fx * scene.width as f32) as u32, (fy * scene.height as f32) as u32)
                }
            };
            rgb.extend_from_slice(&c);
        }
    }
    Image { width: w, height: h, rgb }
}

/// BT.601 full range, as the JPEG/JFIF colour space is.
pub fn yuv(c: [u8; 3]) -> [u8; 3] {
    let (r, g, b) = (c[0] as f32, c[1] as f32, c[2] as f32);
    let y = 0.299 * r + 0.587 * g + 0.114 * b;
    let u = -0.168_736 * r - 0.331_264 * g + 0.5 * b + 128.0;
    let v = 0.5 * r - 0.418_688 * g - 0.081_312 * b + 128.0;
    [y.round().clamp(0.0, 255.0) as u8, u.round().clamp(0.0, 255.0) as u8, v.round().clamp(0.0, 255.0) as u8]
}

/// The bytes on the bus for one frame of `out`.
pub fn encode(out: &Output, img: &Image) -> Vec<u8> {
    let px = (img.width * img.height) as usize;
    match out.format {
        PixelFormat::Rgb565 { big_endian } => {
            let mut v = Vec::with_capacity(px * 2);
            for c in img.rgb.as_chunks::<3>().0 {
                let p = ((c[0] as u16 >> 3) << 11) | ((c[1] as u16 >> 2) << 5) | (c[2] as u16 >> 3);
                v.extend_from_slice(&if big_endian { p.to_be_bytes() } else { p.to_le_bytes() });
            }
            v
        }
        PixelFormat::Y8 => img.rgb.as_chunks::<3>().0.iter().map(|c| yuv(*c)[0]).collect(),
        PixelFormat::Yuv422(order) => {
            let mut v = Vec::with_capacity(px * 2);
            for row in img.rgb.chunks_exact(img.width as usize * 3) {
                let mut x = 0;
                while x < img.width as usize {
                    let a = yuv([row[x * 3], row[x * 3 + 1], row[x * 3 + 2]]);
                    // an odd last pixel pairs with itself
                    let n = if x + 1 < img.width as usize { x + 1 } else { x };
                    let b = yuv([row[n * 3], row[n * 3 + 1], row[n * 3 + 2]]);
                    let (u, w) = (((a[1] as u16 + b[1] as u16) / 2) as u8, ((a[2] as u16 + b[2] as u16) / 2) as u8);
                    v.extend_from_slice(&match order {
                        YuvOrder::Yuyv => [a[0], u, b[0], w],
                        YuvOrder::Yvyu => [a[0], w, b[0], u],
                        YuvOrder::Uyvy => [u, a[0], w, b[0]],
                        YuvOrder::Vyuy => [w, a[0], u, b[0]],
                    });
                    x += 2;
                }
            }
            v
        }
        PixelFormat::Raw { bits, order } => {
            let mut v = Vec::with_capacity(px * if bits > 8 { 2 } else { 1 });
            for (i, c) in img.rgb.as_chunks::<3>().0.iter().enumerate() {
                let (x, y) = (i as u32 % img.width, i as u32 / img.width);
                let s = c[order.channel(x, y)] as u16;
                if bits > 8 { v.extend_from_slice(&(s << (bits - 8)).to_le_bytes()); } else { v.push(s as u8); }
            }
            v
        }
        PixelFormat::Jpeg => {
            let mut v = Vec::new();
            let mut e = jpeg_encoder::Encoder::new(&mut v, out.jpeg_quality.clamp(1, 100));
            // the OmniVision compressors code 4:2:2, the format their ISP produces
            e.set_sampling_factor(jpeg_encoder::SamplingFactor::R_4_2_2);
            let (w, h) = (img.width.min(u16::MAX as u32) as u16, img.height.min(u16::MAX as u32) as u16);
            if e.encode(&img.rgb, w, h, jpeg_encoder::ColorType::Rgb).is_err() { return Vec::new(); }
            v
        }
    }
}

/// The bytes the sensor puts on the bus for frame number `seq` of `out`, looking at `scene`.
pub fn frame(out: &Output, scene: &Image, seq: u64) -> Vec<u8> { encode(out, &render(out, scene, seq)) }

/// The JPEG quality standing in for an OmniVision quantisation scale (QS): the drivers write
/// 0..63, lower is finer. A guess: no datasheet gives the tables the scale multiplies.
pub fn quality_from_qs(qs: u8) -> u8 { (95i32 - 2 * qs as i32).clamp(10, 95) as u8 }

/// A 16-bit register pointer, as the OmniVision sensors with 16-bit addresses use: two address
/// bytes, high first, after a write-addressed start; data bytes and reads advance it.
#[derive(Default, Clone, Copy, Debug, emu_snap::Snap)]
pub struct RegPtr16 { pub ptr: u16, phase: u8 }
impl RegPtr16 {
    pub fn start(&mut self, read: bool) { if !read { self.phase = 0; } }
    /// `Some(reg)` when `b` is data for `reg` (the pointer moves on), `None` for an address byte.
    pub fn write(&mut self, b: u8) -> Option<u16> {
        match self.phase {
            0 => { self.ptr = (b as u16) << 8; self.phase = 1; None }
            1 => { self.ptr |= b as u16; self.phase = 2; None }
            _ => { let r = self.ptr; self.ptr = self.ptr.wrapping_add(1); Some(r) }
        }
    }
    /// The register a read returns; the pointer moves on.
    pub fn read(&mut self) -> u16 { let r = self.ptr; self.ptr = self.ptr.wrapping_add(1); r }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use esp_periph::i2c::I2cDevice;

    // SCCB as esp32-camera's driver/sccb-ng.c does it: a write is address + data in one
    // transaction; a read sets the register in a write and reads one byte in another.
    pub fn sccb_write8(d: &mut dyn I2cDevice, reg: u8, v: u8) -> bool { let ok = d.start(false) && d.write(reg) && d.write(v); d.stop(); ok }
    pub fn sccb_read8(d: &mut dyn I2cDevice, reg: u8) -> Option<u8> {
        if !d.start(false) || !d.write(reg) { d.stop(); return None; }
        d.stop();
        if !d.start(true) { d.stop(); return None; }
        let v = d.read(); d.stop(); Some(v)
    }
    pub fn sccb_write16(d: &mut dyn I2cDevice, reg: u16, v: u8) -> bool { let ok = d.start(false) && d.write((reg >> 8) as u8) && d.write(reg as u8) && d.write(v); d.stop(); ok }
    pub fn sccb_read16(d: &mut dyn I2cDevice, reg: u16) -> Option<u8> {
        if !d.start(false) || !d.write((reg >> 8) as u8) || !d.write(reg as u8) { d.stop(); return None; }
        d.stop();
        if !d.start(true) { d.stop(); return None; }
        let v = d.read(); d.stop(); Some(v)
    }
    /// esp32-camera's `set_reg_bits`: read, change `mask << offset`, write back.
    pub fn set_bits8(d: &mut dyn I2cDevice, reg: u8, offset: u8, mask: u8, value: u8) {
        let c = sccb_read8(d, reg).unwrap();
        sccb_write8(d, reg, (c & !(mask << offset)) | ((value & mask) << offset));
    }
    pub fn set_bits16(d: &mut dyn I2cDevice, reg: u16, offset: u8, mask: u8, value: u8) {
        let c = sccb_read16(d, reg).unwrap();
        sccb_write16(d, reg, (c & !(mask << offset)) | ((value & mask) << offset));
    }

    /// (width, height) from a baseline JPEG's SOF0 segment, and whether it ends in EOI.
    pub fn jpeg_size(j: &[u8]) -> Option<(u32, u32)> {
        if j.get(..3)? != [0xff, 0xd8, 0xff] || j.get(j.len() - 2..)? != [0xff, 0xd9] { return None; }
        let mut i = 2;
        while i + 9 < j.len() {
            if j[i] != 0xff { return None; }
            let len = u16::from_be_bytes([j[i + 2], j[i + 3]]) as usize;
            if j[i + 1] == 0xc0 { return Some((u16::from_be_bytes([j[i + 7], j[i + 8]]) as u32, u16::from_be_bytes([j[i + 5], j[i + 6]]) as u32)); }
            i += 2 + len;
        }
        None
    }

    fn out(w: u32, h: u32, format: PixelFormat) -> Output { Output { width: w, height: h, format, hmirror: false, vflip: false, pattern: None, jpeg_quality: 80, window: FULL } }

    #[test]
    fn formats_carry_the_scene() {
        let scene = Image::new(2, 1, vec![255, 0, 0, 0, 0, 255]).unwrap();
        assert_eq!(frame(&out(2, 1, PixelFormat::Rgb565 { big_endian: true }), &scene, 0), [0xf8, 0x00, 0x00, 0x1f]);
        assert_eq!(frame(&out(2, 1, PixelFormat::Rgb565 { big_endian: false }), &scene, 0), [0x00, 0xf8, 0x1f, 0x00]);
        assert_eq!(frame(&out(2, 1, PixelFormat::Y8), &scene, 0), [76, 29]);
        let yuyv = frame(&out(2, 1, PixelFormat::Yuv422(YuvOrder::Yuyv)), &scene, 0);
        assert_eq!((yuyv[0], yuyv[2]), (76, 29));
        let uyvy = frame(&out(2, 1, PixelFormat::Yuv422(YuvOrder::Uyvy)), &scene, 0);
        assert_eq!(uyvy, [yuyv[1], yuyv[0], yuyv[3], yuyv[2]]);
    }

    #[test]
    fn window_mirror_and_flip_move_the_picture() {
        let scene = Image::new(2, 2, vec![1, 1, 1, 2, 2, 2, 3, 3, 3, 4, 4, 4]).unwrap();
        let mut o = out(2, 2, PixelFormat::Y8);
        o.format = PixelFormat::Rgb565 { big_endian: true };
        let px = |o: &Output| render(o, &scene, 0).rgb.chunks(3).map(|c| c[0]).collect::<Vec<_>>();
        assert_eq!(px(&o), [1, 2, 3, 4]);
        o.hmirror = true;
        assert_eq!(px(&o), [2, 1, 4, 3]);
        o.vflip = true;
        assert_eq!(px(&o), [4, 3, 2, 1]);
        o.hmirror = false; o.vflip = false; o.window = [0.5, 0.5, 1.0, 1.0];
        assert_eq!(px(&o), [4, 4, 4, 4]);
        o.pattern = Some(TestPattern::Solid([9, 9, 9]));
        assert_eq!(px(&o), [9, 9, 9, 9]);
    }

    #[test]
    fn jpeg_is_a_baseline_stream_of_the_size_asked() {
        let card = TestCard::new();
        let j = frame(&out(320, 240, PixelFormat::Jpeg), card.scene().0, 0);
        assert_eq!(jpeg_size(&j), Some((320, 240)));
        assert!(j.len() < 320 * 240 / 5, "fits esp32-camera's JPEG buffer of w*h/5: {} bytes", j.len());
    }

    #[test]
    fn color_bars_are_eight_bars() {
        let mut o = out(8, 1, PixelFormat::Rgb565 { big_endian: true });
        o.pattern = Some(TestPattern::ColorBars);
        assert_eq!(render(&o, &Image::new(1, 1, vec![0; 3]).unwrap(), 0).rgb.chunks(3).map(|c| [c[0], c[1], c[2]]).collect::<Vec<_>>(), BARS);
    }

    #[test]
    fn regptr16_takes_two_address_bytes_then_advances() {
        let mut p = RegPtr16::default();
        p.start(false);
        assert_eq!((p.write(0x30), p.write(0x0a), p.write(1), p.write(2)), (None, None, Some(0x300a), Some(0x300b)));
        p.start(true);
        assert_eq!(p.read(), 0x300c);
    }
}
