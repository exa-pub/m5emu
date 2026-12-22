//! The ESP32-P4's pixel-processing accelerator (PPA, 0x5008_7000): its scale-rotate-mirror (SRM)
//! and blend units take their pictures from 2D-DMA TX channels and give theirs to an RX channel
//! (`dma2d.rs`, `PERI_SEL` 1 for SRM, 2 and 3 for blend).
//!
//! Sources: `register/hw_ver1/soc/ppa_reg.h` (ESP-IDF f0114250), how ESP-IDF drives it:
//! `esp_hal_ppa/esp32p4/include/hal/ppa_ll.h`, `esp_driver_ppa/src/ppa_srm.c`, `ppa_blend.c`, `ppa_fill.c`.
//!
//! - SRM (`SR_SCAL_ROTATE` 0x64): the input block scaled by `int + frag / 16` in x and y (nearest
//!   pixel), mirrored in x and y, then turned counter-clockwise by 0, 90, 180 or 270 degrees,
//!   from the color mode `SR_RX_CM` to `SR_TX_CM` (0x20: 0 ARGB8888, 1 RGB888, 2 RGB565, 8 YUV420,
//!   9 YUV422, 12 GRAY8), with the RX byte and RGB swaps (0x28) and alpha update (0x38). Started by
//!   `SCAL_ROTATE_START` (bit 27).
//! - Blend (`BLEND_TRANS_MODE` 0x34, started by `BLEND_TRANS_MODE_UPDATE` with `BLEND_EN`): the
//!   foreground over the background by their alphas (`BLEND_COLOR_MODE` 0x24: background
//!   [3:0], foreground [7:4] with A8/A4 taking their color from `BLEND_RGB` 0x48, output [11:8]);
//!   bypass gives the background; fill gives `BLEND_TX_SIZE` (0x3C) pixels of `BLEND_FIX_PIXEL`
//!   (0x4C, ARGB8888) in the output's color mode without reading anything.
//! - `INT_RAW` (0x10) bit 0 SR EOF, bit 1 blend EOF, at the end of each operation; source 96.
//!
//! Guesses: the order of mirror and rotation, and nearest-pixel scaling (silicon interpolates);
//! YUV pixels are taken as gray (their Y) and written as gray with neutral chroma; color keys
//! and the CLUT modes (L4/L8) are not modelled.
use crate::dma2d::{Engines, Picture};
use esp_periph::{Device, WriteEffect};

/// The most output pixels one PPA operation produces in the model (4096 × 4096).
const MAX_OUT_PIXELS: usize = 1 << 24;

const INT_RAW: u32 = 0x10; const INT_ST: u32 = 0x14; const INT_ENA: u32 = 0x18; const INT_CLR: u32 = 0x1c;
const SR_COLOR_MODE: u32 = 0x20; const BLEND_COLOR_MODE: u32 = 0x24; const SR_BYTE_ORDER: u32 = 0x28; const BLEND_BYTE_ORDER: u32 = 0x2c;
const BLEND_TRANS_MODE: u32 = 0x34; const SR_FIX_ALPHA: u32 = 0x38; const BLEND_TX_SIZE: u32 = 0x3c; const BLEND_FIX_ALPHA: u32 = 0x40;
const BLEND_RGB: u32 = 0x48; const BLEND_FIX_PIXEL: u32 = 0x4c; const SR_SCAL_ROTATE: u32 = 0x64;
const SR_START: u32 = 1 << 27; const BLEND_EN: u32 = 1; const BLEND_BYPASS: u32 = 2; const BLEND_FILL: u32 = 4; const BLEND_UPDATE: u32 = 8;
const INT_SR_EOF: u32 = 1; const INT_BLEND_EOF: u32 = 2;
/// The configuration words the engines read.
const USED: [u32; 13] = [INT_RAW, INT_ENA, SR_COLOR_MODE, BLEND_COLOR_MODE, SR_BYTE_ORDER, BLEND_BYTE_ORDER, BLEND_TRANS_MODE, SR_FIX_ALPHA,
                         BLEND_TX_SIZE, BLEND_FIX_ALPHA, BLEND_RGB, BLEND_FIX_PIXEL, SR_SCAL_ROTATE];

#[derive(emu_snap::Snap)]
pub struct Ppa { regs: Vec<u32>, sr_started: bool, blend_started: bool, debug: bool }

impl Default for Ppa {
    fn default() -> Self {
        let mut regs = vec![0; 0x100 / 4];
        // reset values: fixed alphas 128, A4/A8 color 128, scale 1.0
        regs[(SR_FIX_ALPHA / 4) as usize] = 128;
        regs[(BLEND_FIX_ALPHA / 4) as usize] = 128 | 128 << 8;
        regs[(BLEND_RGB / 4) as usize] = 0x80_8080;
        regs[(SR_SCAL_ROTATE / 4) as usize] = 1 | 1 << 12;
        Ppa { regs, sr_started: false, blend_started: false, debug: false }
    }
}

/// A pixel: blue, green, red, alpha.
type Px = [u8; 4];

/// Bytes per pixel × 2 of a color mode.
fn bytes2(cm: u32) -> usize { match cm { 0 => 8, 1 => 6, 2 | 9 => 4, 8 => 3, 12 | 6 => 2, 7 | 5 => 1, _ => 4 } }

/// The pixels of `data` in color mode `cm` (`byte_swap`, `rgb_swap` as the RX swaps say).
fn decode(data: &[u8], cm: u32, byte_swap: bool, rgb_swap: bool, a_rgb: Px) -> Vec<Px> {
    let mut d = data.to_vec();
    if byte_swap { for c in d.chunks_exact_mut(2) { c.swap(0, 1); } }
    let mut px: Vec<Px> = match cm {
        0 => d.chunks_exact(4).map(|c| [c[0], c[1], c[2], c[3]]).collect(),
        1 => d.chunks_exact(3).map(|c| [c[0], c[1], c[2], 255]).collect(),
        2 => d.chunks_exact(2).map(|c| {
            let v = u16::from_le_bytes([c[0], c[1]]);
            let (r, g, b) = ((v >> 11) & 0x1f, (v >> 5) & 0x3f, v & 0x1f);
            [((b << 3) | (b >> 2)) as u8, ((g << 2) | (g >> 4)) as u8, ((r << 3) | (r >> 2)) as u8, 255]
        }).collect(),
        6 => d.iter().map(|&a| [a_rgb[0], a_rgb[1], a_rgb[2], a]).collect(),
        7 => d.iter().flat_map(|&b| [b & 0xf, b >> 4]).map(|a| [a_rgb[0], a_rgb[1], a_rgb[2], a << 4 | a]).collect(),
        12 => d.iter().map(|&y| [y, y, y, 255]).collect(),
        // YUV422 (Y U Y V): the Y of each pixel
        9 => d.chunks_exact(4).flat_map(|q| [[q[0], q[0], q[0], 255], [q[2], q[2], q[2], 255]]).collect(),
        // YUV420 as ESP-IDF packs it (Y Y U / Y Y V per two pixels of a line): its Y
        8 => d.chunks_exact(3).flat_map(|q| [[q[0], q[0], q[0], 255], [q[1], q[1], q[1], 255]]).collect(),
        _ => d.chunks_exact(4).map(|c| [c[0], c[1], c[2], c[3]]).collect(),
    };
    if rgb_swap { for p in px.iter_mut() { p.swap(0, 2); } }
    px
}

fn encode(px: &[Px], cm: u32) -> Vec<u8> {
    let gray = |p: &Px| ((p[2] as u32 * 77 + p[1] as u32 * 150 + p[0] as u32 * 29) >> 8) as u8;
    match cm {
        0 => px.iter().flat_map(|p| *p).collect(),
        1 => px.iter().flat_map(|p| [p[0], p[1], p[2]]).collect(),
        2 => px.iter().flat_map(|p| ((p[2] as u16 >> 3) << 11 | (p[1] as u16 >> 2) << 5 | p[0] as u16 >> 3).to_le_bytes()).collect(),
        12 => px.iter().map(gray).collect(),
        9 => px.chunks(2).flat_map(|q| [gray(&q[0]), 128, gray(q.get(1).unwrap_or(&q[0])), 128]).collect(),
        8 => px.chunks(2).flat_map(|q| [gray(&q[0]), gray(q.get(1).unwrap_or(&q[0])), 128]).collect(),
        _ => px.iter().flat_map(|p| *p).collect(),
    }
}

/// The alpha update of `FIX_ALPHA`-style fields: mode 1 replaces, 2 scales by `fix` / 256; `inv` inverts first.
fn alpha(px: &mut [Px], fix: u32, mode: u32, inv: bool) {
    for p in px.iter_mut() {
        if inv { p[3] = 255 - p[3]; }
        match mode { 1 => p[3] = fix as u8, 2 => p[3] = ((p[3] as u32 * fix) >> 8) as u8, _ => {} }
    }
}

/// The foreground `f` over the background `b`, each with its alpha: the colors weighted by them and
/// divided by the resulting one. The order of the roundings is a **guess** that gives the result
/// ESP-IDF's `ppa_blend_basic_data_correctness_check` expects of silicon.
fn over(b: Px, f: Px) -> Px {
    let div = |n: u32, d: u32| (n + d / 2) / d;
    let (ba, fa) = (b[3] as u32, f[3] as u32);
    let a = fa + div(ba * (255 - fa), 255);
    if a == 0 { return [0; 4]; }
    let c = |i: usize| div(div(b[i] as u32 * ba, 255) * (255 - fa) + f[i] as u32 * fa, a).min(255) as u8;
    [c(0), c(1), c(2), a as u8]
}

impl Ppa {
    fn r(&self, off: u32) -> u32 { self.regs[(off / 4) as usize] }
    /// Whether a unit was started and waits for the 2D-DMA.
    pub fn pending(&self) -> bool { self.sr_started || self.blend_started }
    pub fn irq(&self) -> bool { self.r(INT_RAW) & self.r(INT_ENA) != 0 }

    fn srm(&mut self, input: &Picture) -> Picture {
        let (cm, sr) = (self.r(SR_COLOR_MODE), self.r(SR_SCAL_ROTATE));
        let (rx_cm, tx_cm) = (cm & 0xf, (cm >> 4) & 0xf);
        let bo = self.r(SR_BYTE_ORDER);
        let mut px = decode(&input.data, rx_cm, bo & 1 != 0, bo & 2 != 0, [0; 4]);
        let fa = self.r(SR_FIX_ALPHA);
        alpha(&mut px, fa & 0xff, (fa >> 8) & 3, fa & 1 << 10 != 0);
        let (w, h) = (input.w * input.bytes2 / bytes2(rx_cm).max(1), input.h);
        let (w, h) = if w * h > px.len() { (px.len() / h.max(1), h) } else { (w, h) };
        let scale = |int: u32, frag: u32| (int as f64 + frag as f64 / 16.0).max(1.0 / 16.0);
        let (sx, sy) = (scale(sr & 0xff, (sr >> 8) & 0xf), scale((sr >> 12) & 0xff, (sr >> 20) & 0xf));
        // the output goes to a 2D-DMA descriptor, whose picture fields are 14 bits
        // (`DMA2D_LL_DESC_2D_FIELD_MAX`, which ESP-IDF's `ppa_do_scale_rotate_mirror` checks the
        // output against); and the model holds at most MAX_OUT_PIXELS of it (**guess**: the
        // hardware streams it, so a firmware's 256-fold upscale must not become one allocation)
        let ow = (((w as f64) * sx) as usize).min(0x3fff);
        let oh = (((h as f64) * sy) as usize).min(0x3fff).min(MAX_OUT_PIXELS / ow.max(1));
        let (mx, my, rot) = (sr & 1 << 28 != 0, sr & 1 << 29 != 0, (sr >> 24) & 3);
        let src = |x: usize, y: usize| -> Px {
            let (x, y) = (if mx { ow - 1 - x } else { x }, if my { oh - 1 - y } else { y });
            let (ix, iy) = (((x as f64) / sx) as usize, ((y as f64) / sy) as usize);
            px.get(iy.min(h.saturating_sub(1)) * w + ix.min(w.saturating_sub(1))).copied().unwrap_or([0; 4])
        };
        // the scaled, mirrored picture is ow × oh; turned counter-clockwise it is (ow × oh) or (oh × ow)
        let (rw, rh) = if rot & 1 == 1 { (oh, ow) } else { (ow, oh) };
        let mut out = Vec::with_capacity(rw * rh);
        for y in 0..rh {
            for x in 0..rw {
                let (u, v) = match rot { 1 => (ow - 1 - y, x), 2 => (ow - 1 - x, oh - 1 - y), 3 => (y, oh - 1 - x), _ => (x, y) };
                out.push(src(u, v));
            }
        }
        if self.debug { eprintln!("[ppa] srm {w}x{h} cm {rx_cm} -> {rw}x{rh} cm {tx_cm}, rotate {rot}, mirror {mx} {my}"); }
        Picture { data: encode(&out, tx_cm), w: rw, h: rh, bytes2: bytes2(tx_cm) }
    }

    fn blend(&mut self, inputs: &[Picture]) -> Picture {
        let (mode, cm) = (self.r(BLEND_TRANS_MODE), self.r(BLEND_COLOR_MODE));
        let (bg_cm, fg_cm, tx_cm) = (cm & 0xf, (cm >> 4) & 0xf, (cm >> 8) & 0xf);
        if mode & BLEND_FILL != 0 {
            let size = self.r(BLEND_TX_SIZE);
            let n = (size & 0x3fff) as usize * ((size >> 14) & 0x3fff) as usize;
            let fix = encode(&[self.r(BLEND_FIX_PIXEL).to_le_bytes()], tx_cm);
            if self.debug { eprintln!("[ppa] fill {} pixels of {:02x?}", n, fix); }
            return Picture { data: fix.iter().copied().cycle().take(n * fix.len()).collect(), w: (size & 0x3fff) as usize, h: ((size >> 14) & 0x3fff) as usize, bytes2: bytes2(tx_cm) };
        }
        let bo = self.r(BLEND_BYTE_ORDER);
        let fa = self.r(BLEND_FIX_ALPHA);
        let Some(bgp) = inputs.first() else { return Picture::default() };
        let mut bg = decode(&bgp.data, bg_cm, bo & 1 != 0, bo & 4 != 0, [0; 4]);
        alpha(&mut bg, fa & 0xff, (fa >> 16) & 3, fa & 1 << 20 != 0);
        if mode & BLEND_BYPASS == 0 {
            if let Some(fgp) = inputs.get(1) {
                let c = self.r(BLEND_RGB);
                let mut fg = decode(&fgp.data, fg_cm, bo & 2 != 0, bo & 8 != 0, [c as u8, (c >> 8) as u8, (c >> 16) as u8, 255]);
                alpha(&mut fg, (fa >> 8) & 0xff, (fa >> 18) & 3, fa & 1 << 21 != 0);
                for (b, f) in bg.iter_mut().zip(fg.iter()) {
                    *b = over(*b, *f);
                }
            }
        }
        if self.debug { eprintln!("[ppa] blend {} pixels, bg cm {bg_cm} fg cm {fg_cm} -> cm {tx_cm}", bg.len()); }
        Picture { data: encode(&bg, tx_cm), w: bgp.w, h: bgp.h, bytes2: bytes2(tx_cm) }
    }
}

impl Engines for Ppa {
    fn started(&self, sel: u32) -> bool { match sel { 1 => self.sr_started, 2 => self.blend_started, _ => false } }
    fn process(&mut self, sel: u32, inputs: &[Picture]) -> Picture {
        match sel {
            1 => {
                self.sr_started = false;
                self.regs[(INT_RAW / 4) as usize] |= INT_SR_EOF;
                inputs.first().map(|p| self.srm(p)).unwrap_or_default()
            }
            2 => {
                self.blend_started = false;
                self.regs[(INT_RAW / 4) as usize] |= INT_BLEND_EOF;
                self.blend(inputs)
            }
            _ => Picture::default(),
        }
    }
}

impl Device for Ppa {
    fn read(&mut self, off: u32) -> u32 {
        match off {
            INT_ST => self.r(INT_RAW) & self.r(INT_ENA),
            0x100 => 0x2307_0510, // PPA_DATE
            o if USED.contains(&o) => self.r(o),
            o if o < 0x100 => { esp_periph::mmio::unmodelled(); self.r(o) }
            _ => { esp_periph::mmio::unmodelled(); 0 }
        }
    }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect {
        match off {
            INT_CLR => self.regs[(INT_RAW / 4) as usize] &= !v,
            SR_SCAL_ROTATE => {
                if v & SR_START != 0 { self.sr_started = true; }
                self.regs[(off / 4) as usize] = v & !SR_START;
            }
            BLEND_TRANS_MODE => {
                if v & BLEND_UPDATE != 0 && v & BLEND_EN != 0 { self.blend_started = true; }
                self.regs[(off / 4) as usize] = v & !BLEND_UPDATE;
            }
            o if USED.contains(&o) => self.regs[(o / 4) as usize] = v,
            o if o < 0x100 => { esp_periph::mmio::unmodelled(); self.regs[(o / 4) as usize] = v }
            _ => esp_periph::mmio::unmodelled(),
        }
        WriteEffect::NONE
    }
    fn irq_sources(&self) -> u64 { self.irq() as u64 }
    fn debug(&mut self, on: bool) { self.debug = on; }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn pic(data: Vec<u8>, w: usize, h: usize, bytes2: usize) -> Picture { Picture { data, w, h, bytes2 } }

    #[test]
    fn srm_turns_a_picture_counter_clockwise() {
        let mut p = Ppa::default();
        p.write(SR_COLOR_MODE, 2 | 2 << 4);
        // 2 × 1 RGB565: A B, turned 90 degrees counter-clockwise: B above A
        p.write(SR_SCAL_ROTATE, 1 | 1 << 12 | 1 << 24 | SR_START);
        assert!(p.started(1));
        let out = p.process(1, &[pic(vec![0x1f, 0, 0, 0xf8], 2, 1, 4)]);
        assert_eq!((out.data, out.w, out.h), (vec![0, 0xf8, 0x1f, 0], 1, 2));
        assert!(!p.pending());
        assert_eq!(p.r(INT_RAW) & INT_SR_EOF, INT_SR_EOF);
    }

    #[test]
    fn srm_scales_by_its_fraction() {
        let mut p = Ppa::default();
        p.write(SR_COLOR_MODE, 1 | 1 << 4);
        p.write(SR_SCAL_ROTATE, 2 | 1 << 12 | SR_START); // x 2.0, y 1.0
        let out = p.process(1, &[pic(vec![1, 2, 3, 4, 5, 6], 2, 1, 6)]);
        assert_eq!(out.data, vec![1, 2, 3, 1, 2, 3, 4, 5, 6, 4, 5, 6]);
    }

    /// The largest scale both ways (255 + 15/16) of a 300 × 300 picture: bounded output.
    #[test]
    fn srm_output_is_bounded() {
        let mut p = Ppa::default();
        p.write(SR_COLOR_MODE, 1 | 1 << 4);
        p.write(SR_SCAL_ROTATE, 0xff | 0xf << 8 | 0xff << 12 | 0xf << 20 | SR_START);
        let out = p.process(1, &[pic(vec![7; 300 * 300 * 3], 300, 300, 6)]);
        assert!(out.w <= 0x3fff && out.h <= 0x3fff && out.w * out.h <= MAX_OUT_PIXELS, "{} x {}", out.w, out.h);
    }

    #[test]
    fn blend_puts_the_foreground_over_the_background_and_fill_repeats_a_pixel() {
        let mut p = Ppa::default();
        p.write(BLEND_COLOR_MODE, 1 | 0 << 4 | 1 << 8); // bg RGB888, fg ARGB8888, out RGB888
        p.write(BLEND_TRANS_MODE, BLEND_EN | BLEND_UPDATE);
        assert!(p.started(2));
        let out = p.process(2, &[pic(vec![0, 0, 200, 0, 0, 200], 2, 1, 6), pic(vec![0, 100, 0, 255, 0, 100, 0, 0], 2, 1, 8)]);
        assert_eq!(out.data, vec![0, 100, 0, 0, 0, 200]);
        p.write(BLEND_TX_SIZE, 3 | 1 << 14);
        p.write(BLEND_FIX_PIXEL, 0x80ff_55aa);
        p.write(BLEND_COLOR_MODE, 2 << 8);
        p.write(BLEND_TRANS_MODE, BLEND_EN | BLEND_FILL | BLEND_UPDATE);
        assert_eq!(p.process(2, &[]).data, [0xfab5u16; 3].map(u16::to_le_bytes).concat());
    }

    /// The pixel of ESP-IDF's `ppa_blend_basic_data_correctness_check`, which silicon passes: a
    /// background alpha scaled by 0.8, a foreground alpha inverted.
    #[test]
    fn blend_weighs_the_background_by_its_alpha_too() {
        let mut p = Ppa::default();
        p.write(BLEND_COLOR_MODE, 1);                                                   // RGB888, ARGB8888 -> ARGB8888
        p.write(BLEND_FIX_ALPHA, 204 | 2 << 16 | 1 << 21);
        p.write(BLEND_TRANS_MODE, BLEND_EN | BLEND_UPDATE);
        let out = p.process(2, &[pic(vec![0x80, 0x40, 0xa0], 1, 1, 6), pic(vec![0, 0x80, 0x80, 0xc0], 1, 1, 8)]);
        assert_eq!(out.data, vec![0x5b, 0x53, 0x96, 0xd8]);
    }
}
