//! Display controllers with the MIPI DCS command set — ILI9341/ILI9342, ST7735S, ST7789,
//! ST7796, GC9A01, GC9107, NV3041A, the AMOLED drivers CO5300 and SH8601, ST77916, AXS15231B,
//! ST7701S: display RAM behind a serial interface. Writes are the DCS set (window, RAMWR /
//! RAMWRC in 16-, 18- or 24-bit pixels, MADCTL, inversion, sleep, on/off, brightness);
//! vendor commands (B0h..FFh) are taken and kept. Reads are modelled to the bit, because
//! firmware identifies the panel by clocking them out one edge at a time: an 8-bit read answers
//! at once, a 24- or 32-bit read after one dummy clock, RAMRD after `ramrd_dummy`. The ILI9342's `D9h`
//! index register that selects which parameter an 8-bit read returns is there too — M5GFX tells
//! the C from the E with it.
//!
//! The interfaces (`Interface`): a D/C pin with eight-bit words; nine-bit words whose first bit
//! is D/C (3-line serial, also the command port of an RGB panel); quad SPI, where every
//! selection starts with a 32-bit header `opcode << 24 | command << 8` — 02h writes a command
//! and its parameters, 32h pixels (on four lines), 03h / 0Bh reads (esp-iot-solution
//! esp_lcd_co5300_spi.c L23-25, esp_lcd_st77916_spi.c L24-27) — and the parallel RGB stream an
//! RGB panel shows instead of its RAM.
//!
//! The RAM is the controller's whole memory (which may be larger than the glass: a 135 × 240
//! panel sits in the middle of the ST7789's 240 × 320), RGB565 with red in the top bits.
//! `frame()` cuts out what the glass shows and applies inversion, sleep, display-off and, on an
//! emissive panel, the brightness register.
use super::{Display, DisplayStatus, Interface, PanelSpec, StreamScan};

/// Where the bytes of a QSPI selection go.
#[derive(Clone, Copy, PartialEq, Eq, Debug, emu_snap::Snap)]
enum Qspi { Header, Data, Ignore }

#[derive(emu_snap::Snap)]
pub struct Panel {
    pub spec: PanelSpec,
    /// the controller's RAM: row-major RGB565 (before inversion)
    pub gram: Vec<u16>,
    pub madctl: u8, pub colmod: u8, pub inverted: bool, pub sleeping: bool, pub on: bool,
    /// TEON (35h) .. TEOFF (34h): the tearing-effect output
    pub te_on: bool,
    /// IDMON (39h): eight colours
    pub idle: bool,
    /// PTLON (12h) shows only the rows of PTLAR (30h), first and last; NORON (13h) ends it
    partial_on: bool, partial: (u16, u16),
    /// VSCRDEF (33h): top fixed area and scrolling area, rows, and VSCRSADD (37h), once set
    scroll: Option<(u16, u16, u16)>,
    /// WRDISBV (51h) and WRCTRLD (53h)
    pub brightness: u8, pub ctrl_display: u8,
    /// 16-bit pixels arrive low byte first (ST7789 RAMCTRL)
    pub little_endian: bool,
    /// the D/C pin: low = command byte, high = parameter or pixel data
    pub dc: bool,
    cmd: u8,
    args: [u8; 16], argn: usize,
    x0: u16, x1: u16, y0: u16, y1: u16, xc: u16, yc: u16,
    pix: [u8; 3], pixn: u8,
    /// bit assembly for clocks that arrive one at a time (nine per word on a 3-line bus)
    shift: u16, nbits: u8,
    /// the QSPI header of the current selection
    hdr: [u8; 4], hdrn: u8, qspi: Qspi,
    /// what the chip shifts out after a read command, MSB first, from bit `out_pos`
    out: Vec<u8>, out_pos: usize,
    /// read cursor for RAMRD
    rxc: u16, ryc: u16,
    /// `D9h`: bit 4 enables parameter selection, the low nibble is the index
    read_index: u8,
    /// parameters last written to the extension registers (for read-back on the E)
    ext: std::collections::HashMap<u8, Vec<u8>>,
    /// the vendor page selected (`Pages`), and the pages' registers by (page, register)
    bank: Option<u8>, banked: std::collections::HashMap<(u8, u8), Vec<u8>>,
    /// bumped whenever what `frame()` would return may have changed
    pub version: u64,
    pub frames: u64,
    pub pixels_written: u64,
    /// the RAM the pixels went to: first and last column, first and last row
    pub drawn: Option<[usize; 4]>,
    pub resets: u64,
}

impl Panel {
    pub fn new(spec: PanelSpec) -> Self {
        let (w, h) = (spec.mem_width, spec.mem_height);
        // DCS power-on defaults: sleep in, display off, 18-bit pixels, window = whole RAM
        Panel { spec, gram: vec![0; w * h], madctl: 0, colmod: 0x66, inverted: false, sleeping: !spec.awake_at_reset, on: spec.on_at_reset || spec.awake_at_reset, te_on: false, idle: false, partial_on: false, partial: (0, h as u16 - 1), scroll: None, brightness: spec.brightness_reset, little_endian: false, ctrl_display: 0, dc: true, cmd: 0, args: [0; 16], argn: 0,
                  x0: 0, x1: w as u16 - 1, y0: 0, y1: h as u16 - 1, xc: 0, yc: 0, pix: [0; 3], pixn: 0, shift: 0, nbits: 0, hdr: [0; 4], hdrn: 0, qspi: Qspi::Header,
                  out: Vec::new(), out_pos: 0, rxc: 0, ryc: 0, read_index: 0, ext: Default::default(), bank: None, banked: Default::default(), version: 0, frames: 0, pixels_written: 0, drawn: None, resets: 0 }
    }

    /// Hardware or software reset: registers to their power-on values; the RAM keeps its contents.
    pub fn reset(&mut self) {
        let (gram, dc, spec, resets, version) = (std::mem::take(&mut self.gram), self.dc, self.spec, self.resets + 1, self.version + 1);
        *self = Self::new(spec);
        self.gram = gram; self.dc = dc; self.resets = resets; self.version = version;
    }

    /// CS went high: a partial word, the QSPI header and the rest of a read are abandoned.
    pub fn deselect(&mut self) { self.nbits = 0; self.shift = 0; self.out.clear(); self.out_pos = 0; self.hdrn = 0; self.qspi = Qspi::Header; }

    fn nine_bit(&self) -> bool { matches!(self.spec.interface, Interface::Spi3 | Interface::Rgb) }

    // ---------------------------------------------------------------- writes
    /// One whole byte from the master with the current D/C level (on a QSPI bus: the next
    /// byte of the selection).
    pub fn write_byte(&mut self, b: u8) {
        if self.spec.interface == Interface::Qspi { return self.qspi_byte(b); }
        if !self.dc { self.command(b); } else { self.parameter(b); }
    }
    /// Pixel or parameter data in bulk (D/C high).
    pub fn write_data(&mut self, data: &[u8]) {
        let mut data = data;
        if self.spec.interface == Interface::Qspi {
            while self.qspi == Qspi::Header && !data.is_empty() { self.qspi_byte(data[0]); data = &data[1..]; }
            if self.qspi == Qspi::Ignore { return; }
        }
        if self.cmd == 0x2c || self.cmd == 0x3c { for &b in data { self.pixel_byte(b); } self.version += 1; }
        else { for &b in data { self.parameter(b); } }
    }

    /// The bytes of a QSPI selection: the header, then what its opcode says.
    fn qspi_byte(&mut self, b: u8) {
        match self.qspi {
            Qspi::Header => {
                self.hdr[self.hdrn as usize] = b; self.hdrn += 1;
                if self.hdrn < 4 { return; }
                let [opcode, _, command, _] = self.hdr;
                // 02h: command with parameters on one line; 32h: pixels on four lines (12h, the
                // same on one line, per LovyanGFX's Bus_QSPI is a guess); 03h / 0Bh: read
                self.qspi = match opcode { 0x02 | 0x12 | 0x32 | 0x03 | 0x0b => Qspi::Data, _ => Qspi::Ignore };
                if self.qspi == Qspi::Data { self.command(command); }
            }
            Qspi::Data => self.parameter(b),
            Qspi::Ignore => {}
        }
    }

    fn command(&mut self, b: u8) {
        self.cmd = b; self.argn = 0; self.pixn = 0;
        self.out.clear(); self.out_pos = 0;
        if self.bank.is_some() && Some(b) != self.spec.pages.select() { return; }       // a vendor page's register: its parameters are kept
        match b {
            0x01 => self.reset(),
            0x10 => { self.sleeping = true; self.version += 1; }
            0x11 => { self.sleeping = false; self.version += 1; }
            0x20 => { self.inverted = false; self.version += 1; }
            0x21 => { self.inverted = true; self.version += 1; }
            0x12 => { self.partial_on = true; self.version += 1; }
            0x13 => { self.partial_on = false; self.scroll = None; self.version += 1; }
            0x38 | 0x39 => { self.idle = b == 0x39; self.version += 1; }
            0x34 => self.te_on = false,
            0x35 => self.te_on = true,
            0x28 => { self.on = false; self.version += 1; }
            0x29 => { self.on = true; self.version += 1; }
            0x2c => { self.xc = self.x0; self.yc = self.y0; self.frames += 1; }
            // RAMWRC continues where the last write stopped
            0x3c => {}
            0x2e => { self.rxc = self.x0; self.ryc = self.y0; self.out = vec![0; 2]; self.out_pos = 16 - (self.spec.ramrd_dummy as usize).min(16); }   // dummy clocks, then pixels on demand
            _ => self.load_read(b),
        }
    }

    fn parameter(&mut self, b: u8) {
        if self.argn < self.args.len() { self.args[self.argn] = b; }
        self.argn += 1;
        if let Some(bank) = self.bank.filter(|_| Some(self.cmd) != self.spec.pages.select()) {
            let n = self.argn.min(self.args.len());
            self.banked.insert((bank, self.cmd), self.args[..n].to_vec());
            self.version += 1;
            return;
        }
        if Some(self.cmd) == self.spec.pages.select() {
            if let Some(bank) = self.argn.checked_sub(1).and_then(|i| self.args.get(..=i)).and_then(|a| self.spec.pages.selected(a)) { self.bank = bank; }
            self.keep_ext();
            return;
        }
        match self.cmd {
            0x2a | 0x2b if self.argn == 4 => {
                let s = u16::from_be_bytes([self.args[0], self.args[1]]);
                let e = u16::from_be_bytes([self.args[2], self.args[3]]);
                if self.cmd == 0x2a { self.x0 = s; self.x1 = e; self.xc = s; } else { self.y0 = s; self.y1 = e; self.yc = s; }
            }
            0x30 if self.argn == 4 => {
                self.partial = (u16::from_be_bytes([self.args[0], self.args[1]]), u16::from_be_bytes([self.args[2], self.args[3]]));
                self.version += 1;
            }
            0x33 if self.argn == 6 => {
                let word = |i: usize| u16::from_be_bytes([self.args[i], self.args[i + 1]]);
                self.scroll = Some((word(0), word(2), self.scroll.map_or(word(0), |s| s.2)));
                self.version += 1;
            }
            0x37 if self.argn == 2 => {
                let (top, height) = self.scroll.map_or((0, self.spec.mem_height as u16), |s| (s.0, s.1));
                self.scroll = Some((top, height, u16::from_be_bytes([self.args[0], self.args[1]])));
                self.version += 1;
            }
            0x36 if self.argn == 1 => { self.madctl = b; self.version += 1; }
            0x3a if self.argn == 1 => self.colmod = b,
            0x51 if self.argn == 1 => { self.brightness = b; self.version += 1; }
            0x53 if self.argn == 1 => { self.ctrl_display = b; self.version += 1; }
            0x2c | 0x3c => { self.pixel_byte(b); self.version += 1; }
            0xd9 if self.argn == 1 => self.read_index = b,
            0xb0 if self.argn == 2 && self.spec.ramctrl_endian => { self.little_endian = b & 0x08 != 0; self.keep_ext(); }
            // extension registers take parameters unless `D9h` has armed a read of them
            0xb0..=0xff if self.read_index & 0x10 == 0 => self.keep_ext(),
            _ => {}
        }
    }
    fn keep_ext(&mut self) { let n = self.argn.min(self.args.len()); self.ext.insert(self.cmd, self.args[..n].to_vec()); }

    fn pixel_byte(&mut self, b: u8) {
        self.pix[self.pixn as usize] = b; self.pixn += 1;
        // the DBI field of COLMOD (bits 2..0): 101 = 16 bits per pixel; 110 = 18 bits and 111 =
        // 24 bits, both in three bytes with the colour left-aligned in each; 011 = two 12-bit
        // pixels in three bytes (ST7789V datasheet §8.8.41, ILI9341 has no such mode)
        if self.colmod & 7 == 3 && !self.spec.colmod_nv {
            if self.pixn < 3 { return; }
            self.pixn = 0;
            let [a, b, c] = self.pix;
            for (r, g, b) in [(a >> 4, a & 15, b >> 4), (b & 15, c >> 4, c & 15)] { self.put(super::rgb565(r * 17, g * 17, b * 17)); }
            return;
        }
        let sixteen = if self.spec.colmod_nv { self.colmod == 0x01 } else { self.colmod & 7 == 5 || (self.spec.colmod_01_16 && self.colmod == 0x01) };
        let px = if sixteen {
            if self.pixn < 2 { return; }
            if self.little_endian { u16::from_le_bytes([self.pix[0], self.pix[1]]) } else { u16::from_be_bytes([self.pix[0], self.pix[1]]) }
        } else {
            if self.pixn < 3 { return; }
            super::rgb565(self.pix[0], self.pix[1], self.pix[2])
        };
        self.pixn = 0;
        self.put(px);
    }
    /// A pixel at the address counters, which move on.
    fn put(&mut self, px: u16) {
        let px = self.glass_order(px);
        let (col, row) = self.map(self.xc, self.yc);
        let (w, h) = (self.spec.mem_width, self.spec.mem_height);
        if col < w && row < h {
            self.gram[row * w + col] = px; self.pixels_written += 1;
            let d = self.drawn.get_or_insert([col, col, row, row]);
            *d = [d[0].min(col), d[1].max(col), d[2].min(row), d[3].max(row)];
        }
        if self.xc >= self.x1 { self.xc = self.x0; if self.yc >= self.y1 { self.yc = self.y0; } else { self.yc += 1; } } else { self.xc += 1; }
    }
    /// On BGR glass the first colour sent lands on the blue stripe unless MADCTL.BGR is set; on
    /// RGB glass the bit swaps them.
    fn glass_order(&self, px: u16) -> u16 {
        if (self.scan_bits() & 0x08 != 0) == self.spec.bgr_glass { px } else { (px >> 11) | (px & 0x07e0) | (px << 11) }
    }
    fn scan_bits(&self) -> u8 { self.madctl & self.spec.madctl_mask }
    /// Address counters to RAM position under MADCTL (MV swaps, MX / MY mirror).
    fn map(&self, xc: u16, yc: u16) -> (usize, usize) {
        let (mut col, mut row) = (xc as usize, yc as usize);
        if self.scan_bits() & 0x20 != 0 { std::mem::swap(&mut col, &mut row); }
        if self.scan_bits() & 0x40 != 0 { col = (self.spec.mem_width - 1).wrapping_sub(col); }
        if self.scan_bits() & 0x80 != 0 { row = (self.spec.mem_height - 1).wrapping_sub(row); }
        (col, row)
    }

    // ---------------------------------------------------------------- reads
    /// Queue the answer to read command `c`. 8-bit reads start at once; RDDID and RDDST have
    /// a dummy clock in front. With `D9h` armed, the selected parameter is returned as an
    /// 8-bit read whatever the command's own length.
    fn load_read(&mut self, c: u8) {
        // BSTON (the booster runs out of sleep), IDMON, PTLON, SLPOUT, NORON, DISON (datasheets of
        // the ILI9341 §8.2.5 and ST7789V §9.1.5)
        let power_mode: u8 = if !self.sleeping { 0x90 } else { 0 } | (self.idle as u8) << 6 | (self.partial_on as u8) << 5 | (!self.partial_on as u8) << 3 | (self.on as u8) << 2;
        let params: Vec<u8> = match c {
            0x04 => vec![0, self.spec.id[0], self.spec.id[1], self.spec.id[2]],
            // RDDST: booster and MADCTL 7:2; IFPF, idle, partial, sleep out, normal; scrolling,
            // inversion, display on, TE (ILI9341 §8.2.4, ST7789V §9.1.4)
            0x09 => vec![0, (!self.sleeping as u8) << 7 | (self.madctl >> 1) & 0x7e, (self.colmod & 7) << 4 | (power_mode >> 3) & 0x0c | (!self.sleeping as u8) << 1 | !self.partial_on as u8,
                         (self.scroll.is_some() as u8) << 7 | (self.inverted as u8) << 5 | (self.on as u8) << 2 | (self.te_on as u8) << 1, 0x00],
            0x0a => vec![power_mode],
            0x0b => vec![self.madctl],
            0x0c => vec![self.colmod],
            0x0d => vec![(self.scroll.is_some() as u8) << 7 | (self.inverted as u8) << 5],
            0x0e => vec![(self.te_on as u8) << 7],
            0x0f => vec![0xc0],
            0x52 => vec![self.brightness],
            0x54 => vec![self.ctrl_display],
            0xda => vec![self.spec.id[0]], 0xdb => vec![self.spec.id[1]], 0xdc => vec![self.spec.id[2]],
            0xd3 => match self.spec.id4 { Some(id) => vec![0, id[0], id[1], id[2]], None => Vec::new() },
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
            // On a QSPI bus the master's own dummy phase (0Bh) or none (03h) stands in for the
            // dummy clock of the serial interface: the parameters follow the header at once
            // (a guess; the drivers checked read nothing longer than a byte).
            // and a DSI read answers in a packet of its own, without one
            0x04 | 0x09 | 0xd3 if matches!(self.spec.interface, Interface::Qspi | Interface::Dsi) => { self.out = params; self.out_pos = 8; }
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
            let (r, b) = if (self.madctl & 0x08 != 0) == self.spec.bgr_glass { (r, b) } else { (b, r) };
            self.out = if self.spec.ramrd_16 && self.colmod & 7 == 5 { super::rgb565(r, g, b).to_be_bytes().to_vec() } else { vec![r, g, b] };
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
    /// clocked in during a read has no parameter to land in. On a 3-line bus the first bit of
    /// every nine is the D/C bit.
    pub fn clock(&mut self, mosi: bool) -> Option<bool> {
        if self.reading() { self.next_out_bit(); }       // the bit that was on the pin has been taken
        if self.nine_bit() && self.nbits == 0 && self.shift == 0 {
            self.dc = mosi; self.shift = 0x100;           // marks the D/C bit as taken
        } else {
            self.shift = (self.shift << 1) | mosi as u16;
            self.nbits += 1;
        }
        if self.nbits == 8 {
            let b = self.shift as u8; self.nbits = 0; self.shift = 0;
            self.write_byte(b);
        }
        if self.reading() { Some(self.peek_out_bit()) } else { None }
    }
    fn peek_out_bit(&mut self) -> bool {
        if self.out_pos >= self.out.len() * 8 && self.cmd == 0x2e && !self.out.is_empty() {
            // refill without consuming (with nothing read out yet there is nothing to refill:
            // `next_out_bit` takes no bit then)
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
    /// switched off, colours inverted when the inversion setting does not suit the glass, and
    /// on an emissive panel as bright as WRDISBV says.
    pub fn frame(&self) -> Vec<u16> {
        let sp = &self.spec;
        if self.sleeping || !self.on { return vec![0; sp.width * sp.height]; }
        let flip = self.inverted != sp.ips;
        // Display Function Control (B6h) of the parts that have its scan bits: SS (second
        // parameter, bit 5) drives the sources S960..S1, GS (bit 6) the gates in reverse, so the
        // glass shows the RAM mirrored (ST7796S datasheet B6h)
        let (ss, gs) = match self.ext.get(&0xb6).and_then(|p| p.get(1)) { Some(&b) if sp.dfc_scan => (b & 0x20 != 0, b & 0x40 != 0), _ => (false, false) };
        let mut out = Vec::with_capacity(sp.width * sp.height);
        for row in sp.y_offset..(sp.y_offset + sp.height).min(sp.mem_height) {
            let row = if gs { sp.mem_height - 1 - row } else { row };
            let n = sp.width.min(sp.mem_width - sp.x_offset);
            // partial mode: rows from PSL to PEL, around the end of the RAM when PEL < PSL
            let (first, last) = (self.partial.0 as usize, self.partial.1 as usize);
            if self.partial_on && if first <= last { !(first..=last).contains(&row) } else { row < first && row > last } { out.extend(std::iter::repeat_n(0, n)); continue; }
            let row = self.scrolled(row);
            let line: Vec<u16> = if ss {
                (sp.x_offset..sp.x_offset + n).map(|c| self.gram[row * sp.mem_width + sp.mem_width - 1 - c]).collect()
            } else { self.gram[row * sp.mem_width + sp.x_offset..row * sp.mem_width + sp.x_offset + n].to_vec() };
            if flip { out.extend(line.iter().map(|p| !p)); } else { out.extend_from_slice(&line); }
        }
        out.resize(sp.width * sp.height, 0);
        if self.scan_bits() & 0x02 != 0 { for line in out.chunks_mut(sp.width) { line.reverse(); } }
        if self.scan_bits() & 0x01 != 0 { out = out.chunks(sp.width).rev().flatten().copied().collect(); }
        if sp.swap_xy { out = (0..sp.width).flat_map(|x| (0..sp.height).map(move |y| (x, y))).map(|(x, y)| out[y * sp.width + x]).collect(); }
        if sp.upside_down { out.reverse(); }
        if sp.rows_reversed { out = out.chunks(sp.shown().0).rev().flatten().copied().collect(); }
        if sp.cols_reversed { out = out.chunks(sp.shown().0).flat_map(|row| row.iter().rev()).copied().collect(); }
        if self.idle { for p in &mut out { *p = if *p & 0x8000 != 0 { 0xf800 } else { 0 } | if *p & 0x0400 != 0 { 0x07e0 } else { 0 } | if *p & 0x0010 != 0 { 0x001f } else { 0 }; } }
        if sp.emissive && self.brightness != 0xff { dim(&mut out, self.brightness); }
        out
    }
}

impl Panel {
    /// The RAM row shown on display line `line`: within the scrolling area the lines start at
    /// VSCRSADD and wrap (ST7789V datasheet §8.14, MADCTL.ML = 0).
    fn scrolled(&self, line: usize) -> usize {
        let Some((top, height, start)) = self.scroll.map(|(t, h, s)| (t as usize, h as usize, s as usize)) else { return line };
        if height == 0 || top + height > self.spec.mem_height || !(top..top + height).contains(&line) || start < top { return line; }
        top + (start - top + line - top) % height
    }
}

/// Scale every channel by `level` / 255.
fn dim(px: &mut [u16], level: u8) {
    let l = level as u32;
    for p in px {
        let (r, g, b) = ((*p as u32 >> 11) & 0x1f, (*p as u32 >> 5) & 0x3f, *p as u32 & 0x1f);
        *p = (((r * l / 255) << 11) | ((g * l / 255) << 5) | (b * l / 255)) as u16;
    }
}

impl Display for Panel {
    fn spec(&self) -> &PanelSpec { &self.spec }
    fn frame(&self) -> Vec<u16> { Panel::frame(self) }
    fn version(&self) -> u64 { self.version }
    fn status(&self) -> DisplayStatus { DisplayStatus { on: self.on, sleeping: self.sleeping, frames: self.frames, pixels_written: self.pixels_written, resets: self.resets } }
    fn gram(&self) -> (Vec<u16>, usize, usize) { (self.gram.clone(), self.spec.mem_width, self.spec.mem_height) }
    fn report(&self) -> String {
        let mut s = format!("{} frames, {} pixels, {} resets; {} sleeping {} inverted {} madctl {:#04x} colmod {:#04x}", self.frames, self.pixels_written, self.resets,
                            if self.on { "on" } else { "off" }, self.sleeping, self.inverted, self.madctl, self.colmod);
        if self.spec.emissive { s += &format!(" brightness {:#04x}", self.brightness); }
        // a board's own firmware sets the glass right: either word on all of them means the
        // glass is described wrong
        if self.on && self.inverted != self.spec.ips { s += " (a negative picture)"; }
        if self.on && (self.scan_bits() & 0x08 != 0) != self.spec.bgr_glass { s += " (red and blue exchanged)"; }
        // the firmware's own windows tell where the glass is: a glass elsewhere shows a shifted picture
        let sp = &self.spec;
        let glass = [sp.x_offset, sp.x_offset + sp.width - 1, sp.y_offset, sp.y_offset + sp.height - 1];
        if let Some(d) = self.drawn.filter(|&d| d != glass) {
            s += &format!("; drawn columns {}..{} rows {}..{}, glass columns {}..{} rows {}..{}", d[0], d[1], d[2], d[3], glass[0], glass[1], glass[2], glass[3]);
        }
        s + &format!("; {} of {} cells of its RAM non-zero", self.gram.iter().filter(|&&px| px != 0).count(), self.gram.len())
    }
    fn reset(&mut self) { Panel::reset(self) }
    fn tearing(&self) -> bool { self.te_on && !self.sleeping }
    fn set_dc(&mut self, level: bool) { self.dc = level; }
    fn dc(&self) -> bool { self.dc }
    fn deselect(&mut self) { Panel::deselect(self) }
    fn write_bits(&mut self, data: &[u8], bits: usize) {
        if bits == 0 { return; }
        if bits % 8 == 0 && !self.nine_bit() && self.nbits == 0 {
            let data = &data[..(bits / 8).min(data.len())];
            if self.dc || self.spec.interface == Interface::Qspi { self.write_data(data); } else { for &b in data { self.write_byte(b); } }
        } else {
            for bit in super::bits_of(data, bits) { self.clock(bit); }
        }
    }
    fn clock(&mut self, mosi: bool) -> Option<bool> { Panel::clock(self, mosi) }
    fn read_bits(&mut self, bits: usize) -> Vec<u8> { Panel::read_bits(self, bits) }
    fn reading(&self) -> bool { Panel::reading(self) }
    fn out_level(&self) -> bool { Panel::out_level(self) }
    /// The RGB interface: the glass shows the stream, whatever the RAM holds, in the colour
    /// order MADCTL.BGR picks.
    fn rgb_frame(&mut self, w: u32, h: u32, rgb565: &[u8]) {
        let (mw, mh) = (self.spec.mem_width, self.spec.mem_height);
        let (w, h) = (w as usize, h as usize);
        let first = |v: Option<&Vec<u8>>| v.and_then(|v| v.first()).copied().unwrap_or(0);
        let (mirror_x, mirror_y) = match self.spec.stream_scan {
            StreamScan::None => (false, false),
            StreamScan::St7701 => (first(self.banked.get(&(0, 0xc7))) & 0x04 != 0, self.madctl & 0x10 != 0),
            StreamScan::Gc9503 => { let b = first(self.ext.get(&0xb1)); (b & 0x01 != 0, b & 0x02 != 0) }
            StreamScan::MadctlMy => (false, self.madctl & 0x80 != 0),
        };
        let (cw, ch) = (w.min(mw), h.min(mh));
        for row in 0..ch {
            for col in 0..cw {
                let i = 2 * (row * w + col);
                let Some(px) = rgb565.get(i..i + 2) else { break };
                let (x, y) = (if mirror_x { cw - 1 - col } else { col }, if mirror_y { ch - 1 - row } else { row });
                self.gram[y * mw + x] = self.glass_order(u16::from_le_bytes([px[0], px[1]]));
            }
        }
        self.frames += 1; self.version += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::display::test_util::{cmd as tcmd, cmd3, qspi};
    use crate::display::{ILI9342C, ILI9342E, ST7789V2_135X240};
    fn cmd(p: &mut Panel, c: u8, params: &[u8]) { tcmd(p, c, params) }
    /// A command clocked in bit by bit, then `dummy` clocks and `bits` read back the way a
    /// bit-banging master samples: the pin before each rising edge.
    pub(crate) fn bitbang_read(p: &mut Panel, c: u8, dummy: usize, bits: usize) -> u32 {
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

    /// A read phase right after RAMRD's command byte, before any pixel was fetched: the line
    /// reads low (once the position underflowed).
    /// ST7789V datasheet §8.14.2 example 1 (TFA 0, VSA 320, VSCSAD 40), §9.1.24 (partial area),
    /// §9.1.31 (idle), §8.8.41 (12-bit pixels).
    #[test]
    fn scrolling_partial_and_idle_modes_change_what_the_glass_shows() {
        let mut p = Panel::new(crate::display::st7789::ST7789);
        for (c, d) in [(0x11u8, &[][..]), (0x21, &[]), (0x3a, &[0x55]), (0x29, &[])] { tcmd(&mut p, c, d); }
        for row in [0u16, 40, 100] {
            tcmd(&mut p, 0x2a, &[0, 0, 0, 0]);
            tcmd(&mut p, 0x2b, &[(row >> 8) as u8, row as u8, (row >> 8) as u8, row as u8]);
            tcmd(&mut p, 0x2c, &(row + 0x1000).to_be_bytes());
        }
        let at = |p: &Panel, y: usize| p.frame()[y * 240];
        tcmd(&mut p, 0x33, &[0, 0, 1, 0x40, 0, 0]);
        tcmd(&mut p, 0x37, &[0, 40]);
        assert_eq!((at(&p, 0), at(&p, 60), at(&p, 280)), (0x1028, 0x1064, 0x1000));
        tcmd(&mut p, 0x13, &[]);
        assert_eq!(at(&p, 0), 0x1000, "normal mode ends scrolling");
        tcmd(&mut p, 0x30, &[0, 30, 0, 50]);
        tcmd(&mut p, 0x12, &[]);
        assert_eq!((at(&p, 0), at(&p, 40), at(&p, 100)), (0, 0x1028, 0));
        tcmd(&mut p, 0x30, &[0, 90, 0, 10]);
        assert_eq!((at(&p, 0), at(&p, 40), at(&p, 100)), (0x1000, 0, 0x1064));
        tcmd(&mut p, 0x13, &[]);
        tcmd(&mut p, 0x2a, &[0, 0, 0, 1]); tcmd(&mut p, 0x2b, &[0, 0, 0, 0]);
        tcmd(&mut p, 0x3a, &[0x53]);
        tcmd(&mut p, 0x2c, &[0xf0, 0x07, 0x9f]);              // F00 and 79F
        assert_eq!((p.frame()[0], p.frame()[1]), (0xf800, crate::display::rgb565(0x77, 0x99, 0xff)));
        tcmd(&mut p, 0x39, &[]);
        assert_eq!((p.frame()[0], p.frame()[1]), (0xf800, 0x07ff), "idle: the top bit of each colour");
    }

    #[test]
    fn reading_before_ramrd_fetched_a_pixel() {
        let mut p = Panel::new(ILI9342C);
        p.dc = false;
        p.write_bits(&[0x2e], 8);
        p.dc = true;
        assert!(p.read_bits(24).iter().all(|&b| b == 0) || p.reading());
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

    const QSPI_PANEL: PanelSpec = PanelSpec { interface: Interface::Qspi, emissive: true, ..PanelSpec::dcs("test-qspi", 8, 4, [1, 2, 3]) };

    #[test]
    fn a_qspi_selection_starts_with_its_header_and_ends_with_chip_select() {
        let mut p = Panel::new(QSPI_PANEL);
        qspi(&mut p, 0x02, 0x3a, &[0x55]);
        qspi(&mut p, 0x02, 0x2a, &[0, 2, 0, 3]);
        qspi(&mut p, 0x02, 0x2b, &[0, 1, 0, 1]);
        // the header and the pixels may come in one transfer (command and address phases) or two
        p.write_bits(&[0x32, 0, 0x2c, 0, 0xf8, 0x00], 48);
        p.write_bits(&[0x07, 0xe0], 16);
        p.deselect();
        assert_eq!((p.gram[8 + 2], p.gram[8 + 3]), (0xf800, 0x07e0));
        // a byte after chip select went high is a header byte again, not a pixel
        p.write_bits(&[0x02, 0, 0x29, 0], 32); p.deselect();
        assert!(p.on);
        // unknown opcodes are ignored to the end of the selection
        p.write_bits(&[0x77, 0, 0x28, 0, 0x28], 40); p.deselect();
        assert!(p.on);
    }

    #[test]
    fn a_qspi_read_answers_after_its_header() {
        let mut p = Panel::new(QSPI_PANEL);
        p.write_bits(&[0x03, 0, 0x0a, 0], 32);
        assert_eq!(p.read_bits(8), [0x08]);
        p.deselect();
        p.write_bits(&[0x0b, 0, 0x04, 0], 32);
        assert_eq!(p.read_bits(24), [1, 2, 3]);
    }

    #[test]
    fn an_emissive_panel_is_as_bright_as_wrdisbv() {
        let mut p = Panel::new(QSPI_PANEL);
        qspi(&mut p, 0x02, 0x11, &[]); qspi(&mut p, 0x02, 0x29, &[]); qspi(&mut p, 0x02, 0x3a, &[0x55]);
        qspi(&mut p, 0x02, 0x2c, &[0xff, 0xff]);
        assert_eq!(p.frame()[0], 0, "brightness resets to 0");
        qspi(&mut p, 0x02, 0x51, &[0xff]);
        assert_eq!(p.frame()[0], 0xffff);
        qspi(&mut p, 0x02, 0x51, &[0x80]);
        assert_eq!(p.frame()[0] >> 11, 0x1f * 0x80 / 255);
    }

    #[test]
    fn nine_bit_words_carry_their_own_dc_bit_and_rgb_frames_replace_the_picture() {
        let spec = PanelSpec { interface: Interface::Rgb, ..PanelSpec::dcs("test-rgb", 4, 2, [0; 3]) };
        let mut p = Panel::new(spec);
        cmd3(&mut p, 0x11, &[]); cmd3(&mut p, 0x29, &[]); cmd3(&mut p, 0x36, &[0x00]);
        assert!(!p.sleeping && p.on);
        cmd3(&mut p, 0xff, &[0x77, 0x01, 0x00, 0x00, 0x10]);
        assert_eq!(p.ext.get(&0xff).map(Vec::as_slice), Some(&[0x77, 0x01, 0x00, 0x00, 0x10][..]));
        let stream: Vec<u8> = (0..8u16).flat_map(|i| (i * 0x0800).to_le_bytes()).collect();
        p.rgb_frame(4, 2, &stream);
        assert_eq!(p.frame()[5], 5 * 0x0800);
        assert_eq!(p.frames, 1);
    }

    /// A 2 × 2 corner of the stream `a b / c d` as a video-mode panel shows it after `cmds`.
    fn corners(spec: PanelSpec, cmds: &[(u8, &[u8])]) -> [u16; 4] {
        let mut p = Panel::new(spec);
        for &(c, params) in cmds { if spec.interface == Interface::Rgb { crate::display::test_util::cmd3(&mut p, c, params) } else { cmd(&mut p, c, params) } }
        for (c, on) in [(0x11, p.sleeping), (0x29, !p.on)] { if on { if spec.interface == Interface::Rgb { crate::display::test_util::cmd3(&mut p, c, &[]) } else { cmd(&mut p, c, &[]) } } }
        let (w, h) = (spec.mem_width, spec.mem_height);
        let mut px = vec![0u16; w * h];
        (px[0], px[w - 1], px[w * (h - 1)], px[w * h - 1]) = (0x001f, 0x07e0, 0xffe0, 0xffff);
        p.rgb_frame(w as u32, h as u32, &px.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<_>>());
        let f = p.frame();
        [f[0], f[w - 1], f[w * (h - 1)], f[w * h - 1]]
    }

    /// The scan directions of the controllers that take a video stream: MADCTL D1 the sources
    /// (left and right), D0 the gates (top and bottom) (JD9165A-A datasheet p. 58, JD9365DA-H3
    /// p. 156, HI8561 p. 149, ST7123 p. 164: "CA", "LA"), the GC9503's B1h (datasheet p. 156),
    /// the ST7703's MY (p. 98). The EK79007 keeps its picture whatever 36h says: its glasses
    /// leave PINCTL high, where the SHLR and UPDN pins rule (EK79007 datasheet p. 12).
    #[test]
    fn a_video_panel_scans_as_its_scan_register_says() {
        use crate::display::{ek79007::EK79007, gc9503::GC9503, hi8561::HI8561_540X1168, ili9881c::ILI9881C_720X1280, jd9165::JD9165, jd9365::JD9365_800X1280, st7102::ST7102_480X480, st7121::ST7121_720X1280, st7123::ST7123_720X1280, st7703::ST7703_720X720};
        let (a, b, c, d) = (0x001f, 0x07e0, 0xffe0, 0xffff);
        let (as_sent, cols, rows, both) = ([a, b, c, d], [b, a, d, c], [c, d, a, b], [d, c, b, a]);
        for spec in [JD9165, JD9365_800X1280, HI8561_540X1168, ST7123_720X1280, ST7121_720X1280, ST7102_480X480] {
            for (v, want) in [(0x00, as_sent), (0x01, rows), (0x02, cols), (0x03, both)] {
                assert_eq!(corners(spec, &[(0x36, &[v])]), want, "{} 36h = {v:02x}h", spec.name);
            }
        }
        for (v, want) in [(0x10, as_sent), (0x11, cols), (0x12, rows), (0x13, both)] { assert_eq!(corners(GC9503, &[(0xb1, &[v])]), want, "B1h = {v:02x}h"); }
        for (v, want) in [(0x00, as_sent), (0x80, rows)] { assert_eq!(corners(ST7703_720X720, &[(0x36, &[v])]), want, "ST7703 36h = {v:02x}h"); }
        // no such bits in 36h, the EK79007 without a colour order either
        for v in 0..=0xffu8 { assert_eq!(corners(EK79007, &[(0x36, &[v])]), as_sent, "EK79007 36h = {v:02x}h"); if v & 0x08 == 0 && v < 0x10 { assert_eq!(corners(ILI9881C_720X1280, &[(0x36, &[v])]), as_sent); } }
    }
}
