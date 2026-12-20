//! Solomon Systech SSD1306 and Sino Wealth SH1106: monochrome OLED drivers with page-addressed
//! GDDRAM, eight rows per byte, the least significant bit on top. One model (`Oled`), the
//! variant set by the spec's `Controller`:
//!
//! - SSD1306: 128 × 64 RAM, page, horizontal and vertical addressing (20h), column and page
//!   ranges (21h, 22h); the charge pump (8Dh 14h) must be on for the glass to light — every
//!   driver checked turns it on (esp-idf esp_lcd_panel_ssd1306.c L165), and the boards here have
//!   no external VCC (a reading of the datasheet, §2: VCC from the charge pump).
//! - SH1106: 132 × 64 RAM, page addressing only (linux ssd130x.c L188), a 128-wide glass at
//!   column 2 (linux fb_sh1106.c L120); 20h..22h are not its commands.
//!
//! Commands with their parameters arrive as a byte stream (D/C low on SPI; after a control byte
//! with D/C# clear on I2C), data bytes go to the RAM. On I2C every message starts with a control
//! byte: Co (bit 7) clear means the rest of the message is of the kind its D/C# bit (bit 6) says;
//! Co set means one byte of that kind follows and then another control byte (SSD1306 datasheet
//! §8.1.5.2). A read returns the status byte, D6 set while the display is off (§8.1.5.2, Read
//! status). Display start line (40h..7Fh), offset (D3h), multiplex ratio (A8h), segment and COM
//! remap (A0h/A1h, C0h/C8h), inversion (A6h/A7h) and entire-display-on (A5h) shape the picture
//! (§10.1, table 10-1). Contrast (81h) is kept but does not dim the picture (a simplification).
use super::{Controller, Display, DisplayStatus, Interface, PanelSpec};
use esp_periph::i2c::I2cDevice;

/// The usual modules mount the glass half a turn from SEG0 / COM0: drivers set both remaps to
/// see it upright (xiaozhi bread-compact-esp32/config.h L51-52 mirror X and Y for the 128 × 32
/// and 128 × 64 SSD1306 and SH1106 modules; esp-idf's init itself sets neither, L168-171).
pub const SSD1306: PanelSpec = PanelSpec { controller: Controller::Ssd1306, interface: Interface::I2c, upside_down: true, ..PanelSpec::dcs("SSD1306", 128, 64, [0; 3]) };
/// The 128 × 32 glasses (xiaozhi bread-compact-wifi/config.h L42): 32 COM lines, rows 0..31 of the RAM.
pub const SSD1306_128X32: PanelSpec = SSD1306.glass("SSD1306-128x32", 128, 32, 0, 0);
pub const SH1106: PanelSpec = PanelSpec { name: "SH1106", controller: Controller::Sh1106, mem_width: 132, x_offset: 2, ..SSD1306 };
/// An SSD1306 on 4-line SPI.
pub const SSD1306_SPI: PanelSpec = PanelSpec { name: "SSD1306-SPI", interface: Interface::Spi4, ..SSD1306 };

pub const SPECS: &[PanelSpec] = &[SSD1306, SSD1306_128X32, SH1106, SSD1306_SPI];

/// The address modes of 20h.
#[derive(Clone, Copy, PartialEq, Eq, Debug, emu_snap::Snap)]
enum Mode { Horizontal, Vertical, Page }

#[derive(emu_snap::Snap)]
pub struct Oled {
    pub spec: PanelSpec,
    /// GDDRAM, `pages` × `mem_width` bytes
    pub ram: Vec<u8>,
    mode: Mode,
    col: usize, page: usize, col_start: usize, col_end: usize, page_start: usize, page_end: usize,
    pub on: bool, pub inverse: bool, pub all_on: bool, pub charge_pump: bool,
    pub contrast: u8, mux: usize, offset: usize, start_line: usize, seg_remap: bool, com_remap: bool,
    /// the command being assembled with its parameters
    cmd: Vec<u8>,
    // I2C framing
    expect_control: bool, continuation: bool, data: bool,
    // SPI
    pub dc: bool, shift: u8, nbits: u8,
    version: u64, writes: u64, resets: u64,
}

impl Oled {
    pub fn new(spec: PanelSpec) -> Self {
        let mut o = Oled { spec, ram: vec![0; spec.mem_width * spec.mem_height / 8], mode: Mode::Page, col: 0, page: 0, col_start: 0, col_end: 0, page_start: 0, page_end: 0,
                           on: false, inverse: false, all_on: false, charge_pump: false, contrast: 0x7f, mux: 63, offset: 0, start_line: 0, seg_remap: false, com_remap: false,
                           cmd: Vec::new(), expect_control: true, continuation: false, data: false, dc: true, shift: 0, nbits: 0, version: 0, writes: 0, resets: 0 };
        o.reset_registers();
        o
    }
    fn sh1106(&self) -> bool { self.spec.controller == Controller::Sh1106 }
    /// Power-on values (SSD1306 datasheet §10, the reset column of the command table).
    fn reset_registers(&mut self) {
        self.mode = Mode::Page; self.col = 0; self.page = 0;
        self.col_start = 0; self.col_end = self.spec.mem_width - 1; self.page_start = 0; self.page_end = self.spec.mem_height / 8 - 1;
        self.on = false; self.inverse = false; self.all_on = false; self.charge_pump = false;
        self.contrast = if self.sh1106() { 0x80 } else { 0x7f };
        self.mux = self.spec.mem_height - 1; self.offset = 0; self.start_line = 0; self.seg_remap = false; self.com_remap = false;
        self.cmd.clear();
        self.version += 1;
    }

    /// How many parameter bytes command `c` takes.
    fn params(&self, c: u8) -> usize {
        match c {
            0x81 | 0xa8 | 0xd3 | 0xd5 | 0xd9 | 0xda | 0xdb | 0x8d | 0xad => 1,
            0x20 if !self.sh1106() => 1,
            0x21 | 0x22 if !self.sh1106() => 2,
            0xa3 => 2,
            0x26 | 0x27 => 6,
            0x29 | 0x2a => 5,
            _ => 0,
        }
    }
    fn command_byte(&mut self, b: u8) {
        self.cmd.push(b);
        if self.cmd.len() <= self.params(self.cmd[0]) { return; }
        let c = std::mem::take(&mut self.cmd);
        self.version += 1;
        let p = |i: usize| c[i] as usize;
        match c[0] {
            0x00..=0x0f => { self.col = (self.col & 0xf0) | p(0) & 0x0f; self.col_start = self.col; }
            0x10..=0x1f => { self.col = (self.col & 0x0f) | (p(0) & 0x0f) << 4; self.col_start = self.col; }
            0x20 if c.len() == 2 => self.mode = match c[1] & 3 { 0 => Mode::Horizontal, 1 => Mode::Vertical, _ => Mode::Page },
            0x21 if c.len() == 3 => { self.col_start = p(1) & 0x7f; self.col_end = p(2) & 0x7f; self.col = self.col_start; }
            0x22 if c.len() == 3 => { self.page_start = p(1) & 7; self.page_end = p(2) & 7; self.page = self.page_start; }
            0x40..=0x7f => self.start_line = p(0) & 0x3f,
            0x81 => self.contrast = c[1],
            0x8d => self.charge_pump = c[1] & 0x04 != 0,
            0xa0 | 0xa1 => self.seg_remap = c[0] & 1 != 0,
            0xa4 | 0xa5 => self.all_on = c[0] & 1 != 0,
            0xa6 | 0xa7 => self.inverse = c[0] & 1 != 0,
            0xa8 => self.mux = (p(1) & 0x3f).max(15),
            0xae | 0xaf => self.on = c[0] & 1 != 0,
            0xb0..=0xb7 => self.page = p(0) & 7,
            0xc0..=0xcf => self.com_remap = c[0] & 0x08 != 0,
            0xd3 => self.offset = p(1) & 0x3f,
            _ => {}
        }
    }
    fn data_byte(&mut self, b: u8) {
        let w = self.spec.mem_width;
        if self.col < w && self.page < self.ram.len() / w { self.ram[self.page * w + self.col] = b; }
        self.writes += 1; self.version += 1;
        match self.mode {
            Mode::Page => { self.col += 1; if self.col >= w { self.col = self.col_start; } }
            Mode::Horizontal => {
                if self.col >= self.col_end { self.col = self.col_start; self.page = if self.page >= self.page_end { self.page_start } else { self.page + 1 }; } else { self.col += 1; }
            }
            Mode::Vertical => {
                if self.page >= self.page_end { self.page = self.page_start; self.col = if self.col >= self.col_end { self.col_start } else { self.col + 1 }; } else { self.page += 1; }
            }
        }
    }
    fn status_byte(&self) -> u8 { if self.on { 0x00 } else { 0x40 } }

    /// Whether the pixel at glass position (x, y) is lit.
    fn lit(&self, x: usize, y: usize) -> bool {
        if y > self.mux { return false; }
        if self.all_on { return true; }
        let com = if self.com_remap { self.mux - y } else { y };
        let row = (com + self.offset + self.start_line) % 64;
        let seg = x + self.spec.x_offset;
        let col = if self.seg_remap { self.spec.mem_width - 1 - seg } else { seg };
        let bit = self.ram.get((row / 8) * self.spec.mem_width + col).is_some_and(|b| b & (1 << (row % 8)) != 0);
        bit != self.inverse
    }
    fn lights(&self) -> bool { self.on && (self.charge_pump || self.sh1106()) }
}

impl Display for Oled {
    fn spec(&self) -> &PanelSpec { &self.spec }
    fn frame(&self) -> Vec<u16> {
        let (w, h) = (self.spec.width, self.spec.height);
        if !self.lights() { return vec![0; w * h]; }
        let mut out: Vec<u16> = (0..h).flat_map(|y| (0..w).map(move |x| (x, y))).map(|(x, y)| if self.lit(x, y) { 0xffff } else { 0 }).collect();
        if self.spec.upside_down { out.reverse(); }
        out
    }
    fn version(&self) -> u64 { self.version }
    fn status(&self) -> DisplayStatus { DisplayStatus { on: self.on, sleeping: !self.lights(), frames: self.writes / (self.ram.len() as u64).max(1), pixels_written: self.writes * 8, resets: self.resets } }
    fn gram(&self) -> (Vec<u16>, usize, usize) {
        let w = self.spec.mem_width;
        let px = (0..self.spec.mem_height).flat_map(|r| (0..w).map(move |c| (r, c))).map(|(r, c)| if self.ram[(r / 8) * w + c] & (1 << (r % 8)) != 0 { 0xffff } else { 0 }).collect();
        (px, w, self.spec.mem_height)
    }
    fn report(&self) -> String {
        format!("{} data bytes, {} resets; {} charge pump {} mux {} start {} offset {} contrast {:#04x}; {} of {} RAM bytes non-zero", self.writes, self.resets,
                if self.on { "on" } else { "off" }, self.charge_pump, self.mux + 1, self.start_line, self.offset, self.contrast, self.ram.iter().filter(|&&b| b != 0).count(), self.ram.len())
    }
    fn reset(&mut self) { self.resets += 1; self.reset_registers(); }
    fn set_dc(&mut self, level: bool) { self.dc = level; }
    fn dc(&self) -> bool { self.dc }
    fn deselect(&mut self) { self.nbits = 0; self.shift = 0; }
    fn write_bits(&mut self, data: &[u8], bits: usize) {
        if bits % 8 == 0 && self.nbits == 0 {
            for &b in &data[..(bits / 8).min(data.len())] { if self.dc { self.data_byte(b) } else { self.command_byte(b) } }
        } else {
            for bit in super::bits_of(data, bits) { self.clock(bit); }
        }
    }
    fn clock(&mut self, mosi: bool) -> Option<bool> {
        self.shift = (self.shift << 1) | mosi as u8; self.nbits += 1;
        if self.nbits == 8 { let b = self.shift; self.nbits = 0; self.shift = 0; if self.dc { self.data_byte(b) } else { self.command_byte(b) } }
        None
    }
    fn read_bits(&mut self, bits: usize) -> Vec<u8> { vec![0; bits.div_ceil(8)] }
}

impl I2cDevice for Oled {
    fn start(&mut self, read: bool) -> bool { if !read { self.expect_control = true; } true }
    fn write(&mut self, b: u8) -> bool {
        if self.expect_control {
            self.continuation = b & 0x80 != 0;
            self.data = b & 0x40 != 0;
            self.expect_control = false;
            return true;
        }
        if self.data { self.data_byte(b) } else { self.command_byte(b) }
        if self.continuation { self.expect_control = true; }
        true
    }
    fn read(&mut self) -> u8 { self.status_byte() }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The chip's own orientation, glass not turned.
    fn flat(spec: PanelSpec) -> Oled { Oled::new(PanelSpec { upside_down: false, ..spec }) }
    /// One I2C message to address 0x3C.
    fn i2c(o: &mut Oled, bytes: &[u8]) { o.start(false); for &b in bytes { o.write(b); } o.stop(); }

    #[test]
    fn esp_idf_init_and_a_bitmap_in_horizontal_mode() {
        let mut o = flat(SSD1306);
        // esp_lcd_panel_io_i2c: control byte 00h then the command and its parameters
        // (esp_lcd_panel_io_i2c.c L165-192, dc_bit_offset 6); panel_ssd1306_init L154-173
        for c in [&[0xa8, 63][..], &[0xda, 0x12], &[0xae], &[0x20, 0x00], &[0x8d, 0x14], &[0xa0], &[0xc0], &[0x81, 0x7f]] {
            i2c(&mut o, &[&[0x00][..], c].concat());
        }
        i2c(&mut o, &[0x00, 0xaf]);
        assert_eq!(o.read() & 0x40, 0, "status: display on");
        // draw_bitmap(0, 8, 16, 24): columns 0..15, page 1, then the data with control byte 40h (L203-213)
        i2c(&mut o, &[0x00, 0x21, 0, 15]);
        i2c(&mut o, &[0x00, 0x22, 1, 1]);
        let mut msg = vec![0x40];
        msg.extend((0..16).map(|i| if i == 3 { 0x81 } else { 0 }));
        i2c(&mut o, &msg);
        let f = o.frame();
        assert_eq!((f[8 * 128 + 3], f[15 * 128 + 3], f[9 * 128 + 3], f[8 * 128 + 4]), (0xffff, 0xffff, 0, 0));
        // all on, inverse
        i2c(&mut o, &[0x00, 0xa7]);
        assert_eq!(o.frame()[0], 0xffff);
    }

    #[test]
    fn single_bytes_with_co_set_and_the_charge_pump() {
        let mut o = flat(SSD1306_128X32);
        // linux ssd130x sends single commands as 80h cmd (ssd130x.h L24); display on without the pump stays dark
        i2c(&mut o, &[0x80, 0xa8, 0x80, 31, 0x80, 0xaf]);
        o.ram[0] = 1;
        assert!(o.frame().iter().all(|&p| p == 0));
        i2c(&mut o, &[0x80, 0x8d, 0x80, 0x14]);
        assert_eq!(o.frame()[0], 0xffff);
        // COM remap: row 0 of the RAM is the bottom row of a 32-line glass
        i2c(&mut o, &[0x00, 0xc8]);
        assert_eq!(o.frame()[31 * 128], 0xffff);
    }

    #[test]
    fn sh1106_has_page_addressing_and_a_wider_ram() {
        let mut o = flat(SH1106);
        // fb_sh1106.c: page B0h+n, column low / high; the glass starts at RAM column 2
        i2c(&mut o, &[0x00, 0xaf, 0xb0, 0x02, 0x10]);
        i2c(&mut o, &[0x40, 0x01, 0x00, 0x01]);
        let f = o.frame();
        assert_eq!((f[0], f[1], f[2]), (0xffff, 0, 0xffff));
        // 20h is not an SH1106 command: the 00h after it sets the column again, no parameter is swallowed
        i2c(&mut o, &[0x00, 0x20, 0x00, 0x40, 0xb1]);
        assert_eq!(o.page, 1);
    }

    #[test]
    fn the_module_glass_is_upright_with_both_remaps() {
        let mut o = Oled::new(SSD1306_128X32);
        i2c(&mut o, &[0x00, 0xa8, 31, 0x8d, 0x14, 0xa1, 0xc8, 0xaf]);
        // what the driver draws at its (0, 0) — column 0, page 0, bit 0 — is the glass's top left
        o.ram[0] = 0x01;
        let f = o.frame();
        assert_eq!((f[0], f.iter().filter(|&&p| p != 0).count()), (0xffff, 1));
    }

    #[test]
    fn spi_with_a_dc_pin() {
        let mut o = flat(SSD1306_SPI);
        o.set_dc(false); o.write_bits(&[0x8d, 0x14, 0xaf, 0xb2, 0x00, 0x10], 48);
        o.set_dc(true); o.write_bits(&[0x80], 8);
        assert_eq!(o.frame()[23 * 128], 0xffff);
    }
}
