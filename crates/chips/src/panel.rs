//! Serial TFT controllers with the MIPI DCS command set — ILI9342C / ILI9342E, ST7789V2,
//! ST7735S: display RAM behind a 4-line (or 3-line, shared data pin) serial interface with a
//! D/C pin. Writes are the DCS set (window, RAMWR in 16- or 18-bit pixels, MADCTL, inversion,
//! sleep, on/off); reads are modelled to the bit, because firmware identifies the panel by
//! clocking them out one edge at a time: an 8-bit read answers at once, a 24- or 32-bit read
//! after one dummy clock, RAMRD after eight. The ILI9342's `D9h` index register that selects
//! which parameter an 8-bit read returns is there too — M5GFX tells the C from the E with it.
//!
//! The RAM is the controller's whole memory (which may be larger than the glass: a 135 × 240
//! panel sits in the middle of the ST7789's 240 × 320), RGB565 with red in the top bits.
//! `frame()` cuts out what the glass shows and applies inversion, sleep and display-off.

/// What distinguishes one controller-and-glass combination from another.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PanelSpec {
    pub name: &'static str,
    /// the controller's RAM, in its own (unrotated) orientation
    pub mem_width: usize, pub mem_height: usize,
    /// the part of it the glass shows
    pub x_offset: usize, pub y_offset: usize, pub width: usize, pub height: usize,
    /// RDDID (04h): manufacturer, version, module
    pub id: [u8; 3],
    /// The colour filter is BGR: with MADCTL.BGR clear the first colour sent lands on blue.
    pub bgr_glass: bool,
    /// Normally-black glass that needs INVON for true colours.
    pub ips: bool,
    /// Extension registers (B0h..FFh) read back what was written to them.
    pub ext_readback: bool,
    /// The glass is mounted half a turn from the controller's own scan direction (drivers
    /// compensate by mirroring both axes in MADCTL).
    pub upside_down: bool,
}
pub const ILI9342C: PanelSpec = PanelSpec { name: "ILI9342C", mem_width: 320, mem_height: 240, x_offset: 0, y_offset: 0, width: 320, height: 240,
                                            id: [0xe3, 0x00, 0x23], bgr_glass: true, ips: true, ext_readback: false, upside_down: false };
pub const ILI9342E: PanelSpec = PanelSpec { name: "ILI9342E", ext_readback: true, ..ILI9342C };
/// The older, not inverted glass of the first M5Stack cores.
pub const ILI9342C_TN: PanelSpec = PanelSpec { name: "ILI9342C-TN", ips: false, ..ILI9342C };
pub const ST7789V2_135X240: PanelSpec = PanelSpec { name: "ST7789V2", mem_width: 240, mem_height: 320, x_offset: 52, y_offset: 40, width: 135, height: 240,
                                                    id: [0x85, 0x85, 0x52], bgr_glass: true, ips: true, ext_readback: false, upside_down: false };
pub const ST7735S_80X160: PanelSpec = PanelSpec { name: "ST7735S", mem_width: 132, mem_height: 162, x_offset: 26, y_offset: 1, width: 80, height: 160,
                                                  id: [0x7c, 0x89, 0xf0], bgr_glass: true, ips: true, ext_readback: false, upside_down: true };
pub const SPECS: &[PanelSpec] = &[ILI9342C, ILI9342E, ILI9342C_TN, ST7789V2_135X240, ST7735S_80X160];
/// A spec by its name, case ignored (`c` and `e` are accepted for the two ILI9342).
pub fn spec_named(name: &str) -> Option<PanelSpec> {
    let name = match name.to_ascii_lowercase().as_str() { "c" => "ili9342c".to_string(), "e" => "ili9342e".to_string(), other => other.to_string() };
    SPECS.iter().copied().find(|s| s.name.eq_ignore_ascii_case(&name))
}

pub struct Panel {
    pub spec: PanelSpec,
    /// the controller's RAM: row-major RGB565 (before inversion)
    pub gram: Vec<u16>,
    pub madctl: u8, pub colmod: u8, pub inverted: bool, pub sleeping: bool, pub on: bool,
    /// the D/C pin: low = command byte, high = parameter or pixel data
    pub dc: bool,
    cmd: u8,
    args: [u8; 16], argn: usize,
    x0: u16, x1: u16, y0: u16, y1: u16, xc: u16, yc: u16,
    pix: [u8; 3], pixn: u8,
    /// bit assembly for clocks that arrive one at a time
    shift: u8, nbits: u8,
    /// what the chip shifts out after a read command, MSB first, from bit `out_pos`
    out: Vec<u8>, out_pos: usize,
    /// read cursor for RAMRD
    rxc: u16, ryc: u16,
    /// `D9h`: bit 4 enables parameter selection, the low nibble is the index
    read_index: u8,
    /// parameters last written to the extension registers (for read-back on the E)
    ext: std::collections::HashMap<u8, Vec<u8>>,
    /// bumped whenever what `frame()` would return may have changed
    pub version: u64,
    pub frames: u64,
    pub pixels_written: u64,
    pub resets: u64,
}

impl Panel {
    pub fn new(spec: PanelSpec) -> Self {
        let (w, h) = (spec.mem_width, spec.mem_height);
        Panel { spec, gram: vec![0; w * h], madctl: 0, colmod: 0x66, inverted: false, sleeping: true, on: false, dc: true, cmd: 0, args: [0; 16], argn: 0,
                  x0: 0, x1: w as u16 - 1, y0: 0, y1: h as u16 - 1, xc: 0, yc: 0, pix: [0; 3], pixn: 0, shift: 0, nbits: 0, out: Vec::new(), out_pos: 0,
                  rxc: 0, ryc: 0, read_index: 0, ext: Default::default(), version: 0, frames: 0, pixels_written: 0, resets: 0 }
    }

    /// Hardware or software reset: registers to their power-on values; the RAM keeps its contents.
    pub fn reset(&mut self) {
        let (gram, dc, spec, resets, version) = (std::mem::take(&mut self.gram), self.dc, self.spec, self.resets + 1, self.version + 1);
        *self = Self::new(spec);
        self.gram = gram; self.dc = dc; self.resets = resets; self.version = version;
    }

    /// CS went high: a partial byte and the rest of a read are abandoned.
    pub fn deselect(&mut self) { self.nbits = 0; self.shift = 0; self.out.clear(); self.out_pos = 0; }

    // ---------------------------------------------------------------- writes
    /// One whole byte from the master with the current D/C level.
    pub fn write_byte(&mut self, b: u8) {
        if !self.dc { self.command(b); } else { self.parameter(b); }
    }
    /// Pixel or parameter data in bulk (D/C high).
    pub fn write_data(&mut self, data: &[u8]) {
        if self.cmd == 0x2c || self.cmd == 0x3c { for &b in data { self.pixel_byte(b); } self.version += 1; }
        else { for &b in data { self.parameter(b); } }
    }

    fn command(&mut self, b: u8) {
        self.cmd = b; self.argn = 0; self.pixn = 0;
        self.out.clear(); self.out_pos = 0;
        match b {
            0x01 => self.reset(),
            0x10 => { self.sleeping = true; self.version += 1; }
            0x11 => { self.sleeping = false; self.version += 1; }
            0x20 => { self.inverted = false; self.version += 1; }
            0x21 => { self.inverted = true; self.version += 1; }
            0x28 => { self.on = false; self.version += 1; }
            0x29 => { self.on = true; self.version += 1; }
            0x2c => { self.xc = self.x0; self.yc = self.y0; self.frames += 1; }
            0x2e => { self.rxc = self.x0; self.ryc = self.y0; self.out = vec![0]; }             // one dummy byte, then pixels on demand
            _ => self.load_read(b),
        }
    }

    fn parameter(&mut self, b: u8) {
        if self.argn < self.args.len() { self.args[self.argn] = b; }
        self.argn += 1;
        match self.cmd {
            0x2a | 0x2b if self.argn == 4 => {
                let s = u16::from_be_bytes([self.args[0], self.args[1]]);
                let e = u16::from_be_bytes([self.args[2], self.args[3]]);
                if self.cmd == 0x2a { self.x0 = s; self.x1 = e; self.xc = s; } else { self.y0 = s; self.y1 = e; self.yc = s; }
            }
            0x36 if self.argn == 1 => self.madctl = b,
            0x3a if self.argn == 1 => self.colmod = b,
            0x2c | 0x3c => { self.pixel_byte(b); self.version += 1; }
            0xd9 if self.argn == 1 => self.read_index = b,
            // extension registers take parameters unless `D9h` has armed a read of them
            0xb0..=0xff if self.read_index & 0x10 == 0 => { let n = self.argn.min(self.args.len()); self.ext.insert(self.cmd, self.args[..n].to_vec()); }
            _ => {}
        }
    }

    fn pixel_byte(&mut self, b: u8) {
        self.pix[self.pixn as usize] = b; self.pixn += 1;
        // DBI[2:0] of COLMOD: 101 = 16 bits per pixel, 110 = 18 bits in three bytes
        let px = if self.colmod & 7 == 5 {
            if self.pixn < 2 { return; }
            u16::from_be_bytes([self.pix[0], self.pix[1]])
        } else {
            if self.pixn < 3 { return; }
            ((self.pix[0] as u16 & 0xf8) << 8) | ((self.pix[1] as u16 & 0xfc) << 3) | (self.pix[2] as u16 >> 3)
        };
        self.pixn = 0;
        // On BGR glass the first colour sent lands on the blue stripe unless MADCTL.BGR is set; on RGB glass the bit swaps them.
        let px = if (self.madctl & 0x08 != 0) == self.spec.bgr_glass { px } else { (px >> 11) | (px & 0x07e0) | (px << 11) };
        let (col, row) = self.map(self.xc, self.yc);
        let (w, h) = (self.spec.mem_width, self.spec.mem_height);
        if col < w && row < h { self.gram[row * w + col] = px; self.pixels_written += 1; }
        if self.xc >= self.x1 { self.xc = self.x0; if self.yc >= self.y1 { self.yc = self.y0; } else { self.yc += 1; } } else { self.xc += 1; }
    }
    /// Address counters to RAM position under MADCTL (MV swaps, MX / MY mirror).
    fn map(&self, xc: u16, yc: u16) -> (usize, usize) {
        let (mut col, mut row) = (xc as usize, yc as usize);
        if self.madctl & 0x20 != 0 { std::mem::swap(&mut col, &mut row); }
        if self.madctl & 0x40 != 0 { col = (self.spec.mem_width - 1).wrapping_sub(col); }
        if self.madctl & 0x80 != 0 { row = (self.spec.mem_height - 1).wrapping_sub(row); }
        (col, row)
    }

    // ---------------------------------------------------------------- reads
    /// Queue the answer to read command `c`. 8-bit reads start at once; RDDID and RDDST have
    /// a dummy clock in front. With `D9h` armed, the selected parameter is returned as an
    /// 8-bit read whatever the command's own length.
    fn load_read(&mut self, c: u8) {
        let power_mode: u8 = 0x08 | (if !self.sleeping { 0x10 } else { 0 }) | (if self.on { 0x04 } else { 0 });
        let params: Vec<u8> = match c {
            0x04 => vec![0, self.spec.id[0], self.spec.id[1], self.spec.id[2]],
            0x09 => vec![0, 0x00, 0x61 | (if self.colmod & 7 == 5 { 0x10 } else { 0 }), (if self.on { 0x04 } else { 0 }), 0x00],
            0x0a => vec![power_mode],
            0x0b => vec![self.madctl],
            0x0c => vec![self.colmod],
            0x0d => vec![if self.inverted { 0x20 } else { 0 }],
            0x0e => vec![0x00],
            0x0f => vec![0xc0],
            0xda => vec![self.spec.id[0]], 0xdb => vec![self.spec.id[1]], 0xdc => vec![self.spec.id[2]],
            0xd3 => vec![0, 0x00, 0x93, 0x42],
            // the E reads its extension registers back; on the C these two answer nothing
            0xb0..=0xff if c != 0xd9 && self.read_index & 0x10 != 0 => match (self.spec.ext_readback, self.ext.get(&c)) {
                (true, Some(written)) => { let mut v = vec![0]; v.extend_from_slice(written); v }
                _ => Vec::new(),
            },
            _ => Vec::new(),
        };
        if params.is_empty() { return; }
        if self.read_index & 0x10 != 0 {
            self.out = vec![params.get((self.read_index & 0x0f) as usize).copied().unwrap_or(0)];
            self.out_pos = 0;
            return;
        }
        match c {
            // 24- and 32-bit reads: one dummy clock, then the parameters after the dummy byte slot
            0x04 | 0x09 | 0xd3 => { self.out = params; self.out_pos = 7; }
            _ => { self.out = params; self.out_pos = 0; }
        }
    }
    fn next_out_bit(&mut self) -> bool {
        if self.out_pos >= self.out.len() * 8 {
            if self.cmd != 0x2e || self.out.is_empty() { return false; }
            // RAMRD: the next pixel, 6 bits per colour left-aligned, in the order the glass has them
            let (col, row) = self.map(self.rxc, self.ryc);
            let px = if col < self.spec.mem_width && row < self.spec.mem_height { self.gram[row * self.spec.mem_width + col] } else { 0 };
            let (r, g, b) = (((px >> 11) as u8) << 3, ((px >> 5) as u8 & 0x3f) << 2, (px as u8 & 0x1f) << 3);
            self.out = if (self.madctl & 0x08 != 0) == self.spec.bgr_glass { vec![r, g, b] } else { vec![b, g, r] };
            self.out_pos = 0;
            if self.rxc >= self.x1 { self.rxc = self.x0; if self.ryc >= self.y1 { self.ryc = self.y0; } else { self.ryc += 1; } } else { self.rxc += 1; }
        }
        let bit = self.out[self.out_pos / 8] & (0x80 >> (self.out_pos % 8)) != 0;
        self.out_pos += 1;
        bit
    }
    /// True while the chip is answering a read: its output pin is driven.
    pub fn reading(&self) -> bool { !self.out.is_empty() }
    /// The level on the output pin before the next clock.
    pub fn out_level(&self) -> bool {
        if self.out_pos < self.out.len() * 8 { self.out[self.out_pos / 8] & (0x80 >> (self.out_pos % 8)) != 0 } else { false }
    }

    /// One SCLK rising edge with `mosi` on the data line. Returns the level the output pin
    /// takes for the following clock, if the chip is driving it. Input bits are assembled
    /// whether or not the chip is answering, so a command byte always ends a read; what is
    /// clocked in during a read has no parameter to land in.
    pub fn clock(&mut self, mosi: bool) -> Option<bool> {
        if self.reading() { self.next_out_bit(); }       // the bit that was on the pin has been taken
        self.shift = (self.shift << 1) | mosi as u8;
        self.nbits += 1;
        if self.nbits == 8 {
            let b = self.shift; self.nbits = 0; self.shift = 0;
            self.write_byte(b);
        }
        if self.reading() { Some(self.peek_out_bit()) } else { None }
    }
    fn peek_out_bit(&mut self) -> bool {
        if self.out_pos >= self.out.len() * 8 && self.cmd == 0x2e {
            // refill without consuming
            let bit = self.next_out_bit();
            self.out_pos -= 1;
            return bit;
        }
        self.out_level()
    }
    /// `bits` clocks of a read phase from a hardware SPI master, packed MSB first.
    pub fn read_bits(&mut self, bits: usize) -> Vec<u8> {
        let mut v = vec![0u8; bits.div_ceil(8)];
        for i in 0..bits {
            let level = self.peek_out_bit();
            if level { v[i / 8] |= 0x80 >> (i % 8); }
            if self.reading() { self.next_out_bit(); }
        }
        v
    }

    // ---------------------------------------------------------------- what is on the glass
    /// The picture on the glass, RGB565, `spec.width` × `spec.height`: black while asleep or
    /// switched off, colours inverted when the inversion setting does not suit the glass.
    pub fn frame(&self) -> Vec<u16> {
        let sp = &self.spec;
        if self.sleeping || !self.on { return vec![0; sp.width * sp.height]; }
        let flip = self.inverted != sp.ips;
        let mut out = Vec::with_capacity(sp.width * sp.height);
        for row in sp.y_offset..sp.y_offset + sp.height {
            let line = &self.gram[row * sp.mem_width + sp.x_offset..row * sp.mem_width + sp.x_offset + sp.width];
            if flip { out.extend(line.iter().map(|p| !p)); } else { out.extend_from_slice(line); }
        }
        if sp.upside_down { out.reverse(); }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn cmd(p: &mut Panel, c: u8, params: &[u8]) { p.dc = false; p.write_byte(c); p.dc = true; p.write_data(params); }
    /// A command clocked in bit by bit, then `dummy` clocks and `bits` read back the way a
    /// bit-banging master samples: the pin before each rising edge.
    fn bitbang_read(p: &mut Panel, c: u8, dummy: usize, bits: usize) -> u32 {
        p.deselect();
        p.dc = false;
        let mut level = false;
        for i in 0..8 { if let Some(l) = p.clock(c & (0x80 >> i) != 0) { level = l; } }
        p.dc = true;
        for _ in 0..dummy { if let Some(l) = p.clock(false) { level = l; } }
        let mut v = 0u32;
        for _ in 0..bits { v = (v << 1) | level as u32; if let Some(l) = p.clock(false) { level = l; } }
        p.deselect();
        v
    }

    #[test]
    fn pixels_land_in_the_window_in_both_colour_depths() {
        let mut p = Panel::new(ILI9342C);
        cmd(&mut p, 0x36, &[0x08]); cmd(&mut p, 0x3a, &[0x55]);
        cmd(&mut p, 0x2a, &[0, 10, 0, 11]); cmd(&mut p, 0x2b, &[0, 20, 0, 20]);
        cmd(&mut p, 0x2c, &[0xf8, 0x00, 0x07, 0xe0]);
        assert_eq!((p.gram[20 * 320 + 10], p.gram[20 * 320 + 11]), (0xf800, 0x07e0));
        cmd(&mut p, 0x3a, &[0x66]);
        cmd(&mut p, 0x2c, &[0xfc, 0x00, 0x00, 0x00, 0x00, 0xfc]);
        assert_eq!((p.gram[20 * 320 + 10], p.gram[20 * 320 + 11]), (0xf800, 0x001f));
        cmd(&mut p, 0x36, &[0x00]);
        cmd(&mut p, 0x2c, &[0xfc, 0x00, 0x00]);
        assert_eq!(p.gram[20 * 320 + 10], 0x001f, "without MADCTL.BGR red and blue trade places");
    }

    #[test]
    fn the_id_comes_after_one_dummy_clock() {
        let mut p = Panel::new(ILI9342C);
        assert_eq!(bitbang_read(&mut p, 0x04, 1, 32) >> 24, 0xe3);
        assert_eq!(bitbang_read(&mut p, 0x04, 1, 32), 0xe300_2300);
    }

    #[test]
    fn eight_bit_reads_start_at_once_and_d9_selects_the_parameter() {
        let mut p = Panel::new(ILI9342C);
        // M5GFX's read_byte: one dummy clock, eight bits, the value is in the upper seven
        let read_byte = |p: &mut Panel, c: u8| ((bitbang_read(p, c, 1, 8) >> 1) & 0x7f) as u8;
        assert_eq!(read_byte(&mut p, 0x0a) & 0x18, 0x08, "normal mode, sleep in");
        cmd(&mut p, 0x11, &[]);
        assert_eq!(read_byte(&mut p, 0x0a) & 0x18, 0x18);
        cmd(&mut p, 0xd9, &[0x12]);
        assert_eq!(read_byte(&mut p, 0xd3), 0x93 & 0x7f);
        cmd(&mut p, 0xd9, &[0x13]);
        assert_eq!(read_byte(&mut p, 0xd3), 0x42);
        // the C does not read DDh / CBh back; the E does
        cmd(&mut p, 0xdd, &[0x01]); cmd(&mut p, 0xd9, &[0x11]);
        assert_eq!(read_byte(&mut p, 0xdd), 0);
        let mut e = Panel::new(ILI9342E);
        cmd(&mut e, 0xdd, &[0x01]); cmd(&mut e, 0xcb, &[0x1c]); cmd(&mut e, 0xd9, &[0x11]);
        assert_eq!((read_byte(&mut e, 0xdd), read_byte(&mut e, 0xcb)), (0x01, 0x1c));
    }

    #[test]
    fn ramrd_returns_what_was_written() {
        let mut p = Panel::new(ILI9342C);
        cmd(&mut p, 0x36, &[0x08]); cmd(&mut p, 0x3a, &[0x55]);
        cmd(&mut p, 0x2a, &[0, 0, 0, 1]); cmd(&mut p, 0x2b, &[0, 0, 0, 0]);
        cmd(&mut p, 0x2c, &[0xf8, 0x00, 0x00, 0x1f]);
        p.dc = false; p.write_byte(0x2e); p.dc = true;
        assert_eq!(p.read_bits(8), [0], "dummy byte");
        assert_eq!(p.read_bits(48), [0xf8, 0, 0, 0, 0, 0xf8]);
    }

    #[test]
    fn the_glass_is_dark_until_woken_and_inversion_is_relative_to_the_panel_type() {
        let mut p = Panel::new(ILI9342C);
        p.gram[0] = 0x1234;
        assert_eq!(p.frame()[0], 0);
        cmd(&mut p, 0x11, &[]); cmd(&mut p, 0x29, &[]);
        assert_eq!(p.frame()[0], !0x1234);
        cmd(&mut p, 0x21, &[]);
        assert_eq!(p.frame()[0], 0x1234);
    }

    #[test]
    fn a_small_glass_shows_its_window_of_the_controller_memory() {
        let mut p = Panel::new(ST7789V2_135X240);
        assert_eq!(bitbang_read(&mut p, 0x04, 1, 32) >> 8, 0x85_8552);
        cmd(&mut p, 0x11, &[]); cmd(&mut p, 0x29, &[]); cmd(&mut p, 0x21, &[]); cmd(&mut p, 0x3a, &[0x55]);
        // the top left pixel of the glass is at (52, 40) of the RAM
        cmd(&mut p, 0x36, &[0x08]);
        cmd(&mut p, 0x2a, &[0, 52, 0, 52]); cmd(&mut p, 0x2b, &[0, 40, 0, 40]);
        cmd(&mut p, 0x2c, &[0xf8, 0x00]);
        let frame = p.frame();
        assert_eq!((frame.len(), frame[0]), (135 * 240, 0xf800));
        // outside the window nothing shows
        cmd(&mut p, 0x2a, &[0, 0, 0, 0]); cmd(&mut p, 0x2b, &[0, 0, 0, 0]);
        cmd(&mut p, 0x2c, &[0xff, 0xff]);
        assert_eq!(p.frame().iter().filter(|&&px| px != 0).count(), 1);
    }
}
