//! Sitronix ST7305: a reflective monochrome LCD driver (`Rlcd`). Commands come on 4-line serial
//! with a D/C pin; the RAM holds one bit per pixel, each byte a block four source pixels wide
//! and two gate lines tall, bit `7 - (2 * (x % 4) + y % 2)` (xiaozhi waveshare/esp32-s3-rlcd-4.2/
//! custom_lcd_display.cc L127-145). CASET counts column units of three such bytes (twelve
//! source pixels), RASET row units of two gate lines; RAMWR fills a window row unit by row
//! unit. The Waveshare 4.2" board addresses column units 12h..2Ah and row units 0..C7h — 300
//! sources × 400 gates (custom_lcd_display.cc L197-311, L325-336) — and mounts the glass a
//! quarter turn, landscape 400 × 300: glass (x, y) is source 299 - y on gate x (its landscape
//! look-up table, L147-166).
//!
//! The board's code does not name the chip; ST7305 is unverified there. Guesses, listed in the
//! README: a set bit is white while INVON (21h) is on, as the driver's colour names say, and
//! black with it off; the RAM is 64 column units × 256 row units; idle mode (38h / 39h) does
//! not change the picture.
use super::{Controller, Display, DisplayStatus, Interface, PanelSpec};

/// RAM 64 × 12 sources by 256 × 2 gates; the glass 400 × 300 at column unit 12h.
pub const ST7305: PanelSpec = PanelSpec { controller: Controller::St7305, interface: Interface::Spi4, mem_width: 64 * 12, mem_height: 512,
                                          x_offset: 0x12 * 12, y_offset: 0, width: 400, height: 300, ..PanelSpec::dcs("ST7305", 1, 1, [0; 3]) };

pub const SPECS: &[PanelSpec] = &[ST7305];

#[derive(emu_snap::Snap)]
pub struct Rlcd {
    pub spec: PanelSpec,
    /// row units × column units × 3 bytes
    pub ram: Vec<u8>,
    pub on: bool, pub sleeping: bool, pub inverted: bool, pub madctl: u8, pub te_on: bool,
    cmd: u8, args: Vec<u8>,
    xs: usize, xe: usize, ys: usize, ye: usize, x: usize, y: usize, byte: usize,
    pub dc: bool, shift: u8, nbits: u8,
    version: u64, writes: u64, frames: u64, resets: u64,
}

const COLS: usize = 64;
const ROWS: usize = 256;

impl Rlcd {
    pub fn new(spec: PanelSpec) -> Self {
        Rlcd { spec, ram: vec![0; COLS * ROWS * 3], on: false, sleeping: true, inverted: false, madctl: 0, te_on: false, cmd: 0, args: Vec::new(),
               xs: 0, xe: COLS - 1, ys: 0, ye: ROWS - 1, x: 0, y: 0, byte: 0, dc: true, shift: 0, nbits: 0, version: 0, writes: 0, frames: 0, resets: 0 }
    }
    fn command(&mut self, b: u8) {
        self.cmd = b; self.args.clear(); self.version += 1;
        match b {
            0x01 => { let ram = std::mem::take(&mut self.ram); let r = self.resets; *self = Rlcd::new(self.spec); self.ram = ram; self.resets = r; }
            0x10 | 0x11 => self.sleeping = b == 0x10,
            0x20 | 0x21 => self.inverted = b == 0x21,
            0x28 | 0x29 => self.on = b == 0x29,
            0x34 | 0x35 => self.te_on = b == 0x35,
            0x2c => { self.x = self.xs; self.y = self.ys; self.byte = 0; self.frames += 1; }
            _ => {}
        }
    }
    fn parameter(&mut self, b: u8) {
        if self.cmd == 0x2c { return self.ram_byte(b); }
        self.args.push(b);
        match (self.cmd, self.args.len()) {
            (0x2a, 2) => { self.xs = self.args[0] as usize % COLS; self.xe = self.args[1] as usize % COLS; }
            (0x2b, 2) => { self.ys = self.args[0] as usize; self.ye = self.args[1] as usize; }
            (0x36, 1) => self.madctl = b,
            _ => {}
        }
    }
    fn ram_byte(&mut self, b: u8) {
        self.ram[(self.y * COLS + self.x) * 3 + self.byte] = b;
        self.writes += 1; self.version += 1;
        self.byte += 1;
        if self.byte < 3 { return; }
        self.byte = 0;
        if self.x >= self.xe { self.x = self.xs; self.y = if self.y >= self.ye { self.ys } else { self.y + 1 }; } else { self.x += 1; }
    }
    /// Source pixel `sx` on gate line `gy`: the bit is set.
    fn bit(&self, sx: usize, gy: usize) -> bool {
        let (unit, within) = (sx / 12, sx % 12);
        let i = ((gy / 2) * COLS + unit) * 3 + within / 4;
        self.ram.get(i).is_some_and(|b| b & (1 << (7 - (2 * (within % 4) + gy % 2))) != 0)
    }
}

impl Display for Rlcd {
    fn spec(&self) -> &PanelSpec { &self.spec }
    /// Reflective: no light of its own, so off or asleep it shows white (the glass without drive).
    fn frame(&self) -> Vec<u16> {
        let sp = &self.spec;
        if !self.on || self.sleeping { return vec![0xffff; sp.width * sp.height]; }
        let sources = sp.height;                       // the glass's height runs along the sources
        let mut out = Vec::with_capacity(sp.width * sp.height);
        for y in 0..sp.height {
            for x in 0..sp.width {
                let white = self.bit(sp.x_offset + sources - 1 - y, sp.y_offset + x) == self.inverted;
                out.push(if white { 0xffff } else { 0 });
            }
        }
        out
    }
    fn version(&self) -> u64 { self.version }
    fn status(&self) -> DisplayStatus { DisplayStatus { on: self.on, sleeping: self.sleeping, frames: self.frames, pixels_written: self.writes * 8, resets: self.resets } }
    fn gram(&self) -> (Vec<u16>, usize, usize) {
        let (w, h) = (COLS * 12, ROWS * 2);
        ((0..h).flat_map(|y| (0..w).map(move |x| (x, y))).map(|(x, y)| if self.bit(x, y) { 0xffff } else { 0 }).collect(), w, h)
    }
    fn report(&self) -> String { format!("{} frames, {} RAM bytes, {} resets; {} sleeping {} inverted {}", self.frames, self.writes, self.resets, if self.on { "on" } else { "off" }, self.sleeping, self.inverted) }
    fn reset(&mut self) { self.resets += 1; self.command(0x01); }
    fn tearing(&self) -> bool { self.te_on && !self.sleeping }
    fn keeps_picture(&self) -> bool { false }
    fn set_dc(&mut self, level: bool) { self.dc = level; }
    fn dc(&self) -> bool { self.dc }
    fn deselect(&mut self) { self.nbits = 0; self.shift = 0; }
    fn write_bits(&mut self, data: &[u8], bits: usize) {
        if bits % 8 == 0 && self.nbits == 0 {
            for &b in &data[..(bits / 8).min(data.len())] { if self.dc { self.parameter(b) } else { self.command(b) } }
        } else {
            for bit in super::bits_of(data, bits) { self.clock(bit); }
        }
    }
    fn clock(&mut self, mosi: bool) -> Option<bool> {
        self.shift = (self.shift << 1) | mosi as u8; self.nbits += 1;
        if self.nbits == 8 { let b = self.shift; self.nbits = 0; self.shift = 0; if self.dc { self.parameter(b) } else { self.command(b) } }
        None
    }
    fn read_bits(&mut self, bits: usize) -> Vec<u8> { vec![0; bits.div_ceil(8)] }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::display::test_util::cmd;

    /// The landscape look-up table of custom_lcd_display.cc L147-166: (byte index, bit) of glass (x, y).
    fn lut(x: usize, y: usize) -> (usize, u8) {
        let inv_y = 300 - 1 - y;
        (( x >> 1) * (300 >> 2) + (inv_y >> 2), 1 << (7 - (((inv_y & 3) << 1) | (x & 1))))
    }

    #[test]
    fn the_waveshare_driver_draws_what_its_lut_says() {
        let mut p = Rlcd::new(ST7305);
        // RLCD_Init L197-311 (the vendor registers are kept, not modelled)
        for (c, params) in [(0xd6, &[0x17, 0x02][..]), (0xd1, &[0x01]), (0xc0, &[0x11, 0x04]), (0xb0, &[0x64]), (0x11, &[]), (0xc9, &[0x00]), (0x36, &[0x48]), (0x3a, &[0x11]),
                            (0xb9, &[0x20]), (0xb8, &[0x29]), (0x21, &[]), (0x2a, &[0x12, 0x2a]), (0x2b, &[0x00, 0xc7]), (0x35, &[0x00]), (0xd0, &[0xff]), (0x38, &[]), (0x29, &[])] {
            cmd(&mut p, c, params);
        }
        // a white buffer with two black pixels, sent as RLCD_Display does (L325-336)
        let mut buf = vec![0xffu8; 400 * 300 / 8];
        for (x, y) in [(0, 0), (399, 150)] { let (i, m) = lut(x, y); buf[i] &= !m; }
        cmd(&mut p, 0x2a, &[0x12, 0x2a]); cmd(&mut p, 0x2b, &[0x00, 0xc7]);
        cmd(&mut p, 0x2c, &buf);
        let f = p.frame();
        assert_eq!((f[0], f[1], f[150 * 400 + 399], f[150 * 400 + 398]), (0, 0xffff, 0, 0xffff));
        assert_eq!(f.iter().filter(|&&px| px == 0).count(), 2);
    }
}
