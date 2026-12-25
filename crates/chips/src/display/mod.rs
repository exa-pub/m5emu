//! Display controllers. Every model implements `Display`: the picture its glass shows, for the
//! page, and the lines it listens on, for the board — a serial bus with a D/C pin, nine-bit
//! three-wire words, quad SPI with its opcode header, or a parallel RGB stream from the SoC's
//! LCD controller. A chip of the function is chosen by its `PanelSpec`: the command set it runs
//! (`Controller`), how it is wired (`Interface`), its RAM and the part of it the glass shows.
//!
//! - `dcs::Panel` — the MIPI DCS controllers (ILI9341/9342, ST7735/7789/7796, GC9A01/9107,
//!   NV3041A, the QSPI AMOLED drivers CO5300 and SH8601, ST77916, AXS15231B, ST7701S on RGB);
//! - `ssd1306::Oled` — the page-addressed monochrome OLED drivers SSD1306 and SH1106 (I2C or SPI);
//! - `ssd1681::Epaper` — the SSD16xx e-paper drivers with their BUSY pin and refresh cycle;
//! - `st7305::Rlcd` — the ST7305 reflective monochrome LCD;
//! - `uc81xx::Epaper` — the UC81xx-class e-paper drivers (JD79653A, SSD2677, SSD2683) with BUSY_N;
//! - `it8951::It8951` — the IT8951 e-paper timing controller with its image memory;
//! - `hub75::Hub75Panel` — HUB75 LED matrices: shift-register column drivers (FM6126A) fed a
//!   parallel bit stream.
pub mod dcs;
pub mod fm6126a;
pub mod hub75;
pub mod ek79007;
pub mod hx8394;
pub mod ili9881c;
pub mod jd9165;
pub mod jd9365;
pub mod hi8561;
pub mod st7102;
pub mod st7121;
pub mod st7123;
pub mod st7703;

pub mod axs15231b;
pub mod co5300;
pub mod gc9107;
pub mod gc9309na;
pub mod gc9503;
pub mod gc9a01;
pub mod gc9d01n;
pub mod ili9341;
pub mod ili9342c;
pub mod it8951;
pub mod nv3023;
pub mod nv3030b;
pub mod nv3041a;
pub mod rm67162;
pub mod sh1106;
pub mod sh8601;
pub mod spd2010;
pub mod ssd1306;
pub mod ssd1677;
pub mod ssd1681;
pub mod ssd16xx;
pub mod ssd2677;
pub mod ssd2683;
pub mod st7305;
pub mod uc81xx;
pub mod jd79653a;
pub mod jd9853;
pub mod st7262;
pub mod st77922;
pub mod st7701s;
pub mod st7735s;
pub mod st7789;
pub mod st77916;
pub mod st7796;
pub mod waveshare_dsi_mcu;

pub use dcs::Panel;
pub use ili9342c::{ILI9342C, ILI9342C_TN, ILI9342E};
pub use st7735s::ST7735S_80X160;
pub use st7789::ST7789V2_135X240;

/// The command set a controller runs, which picks the model.
#[derive(Clone, Copy, PartialEq, Eq, Debug, emu_snap::Snap)]
pub enum Controller {
    /// MIPI DCS: CASET / RASET / RAMWR into colour RAM (`dcs::Panel`)
    Dcs,
    /// page-addressed 1-bit GDDRAM, SSD1306 command set (`ssd1306::Oled`)
    Ssd1306,
    /// the same with page addressing only and a 132-column RAM (`ssd1306::Oled`)
    Sh1106,
    /// SSD16xx e-paper: two 1-bit RAMs, an update sequence, BUSY (`ssd1681::Epaper`)
    Ssd16xx,
    /// ST7305 reflective LCD: 1 bit per pixel in 4 × 2 blocks (`st7305::Rlcd`)
    St7305,
    /// UC81xx-class e-paper: data RAMs 10h / 13h, refresh 12h, BUSY_N (`uc81xx::Epaper`)
    Uc81xx,
    /// IT8951 e-paper timing controller: preamble words, image memory, LUT engines (`it8951::It8951`)
    It8951,
    /// HUB75 LED matrix: column shift registers, row address, latch and output enable (`hub75::Hub75Panel`)
    Hub75,
}

/// How the controller hears the SoC.
#[derive(Clone, Copy, PartialEq, Eq, Debug, emu_snap::Snap)]
pub enum Interface {
    /// Serial with a D/C pin (4-line SPI): eight-bit words, the pin says command or data.
    Spi4,
    /// 3-line serial: nine-bit words, the first bit says command (0) or data (1).
    Spi3,
    /// Quad SPI: with chip select low, a transfer begins with an opcode byte and 24 address
    /// bits holding the command in bits 15..8; parameters and pixels follow on one or four lines.
    Qspi,
    /// Commands on 3-line serial, pixels on a parallel RGB bus refreshed by the SoC.
    Rgb,
    /// I2C, a control byte in front of commands and data.
    I2c,
    /// MIPI-DSI: DCS commands as packets from the SoC's DSI host, pixels as its video stream.
    Dsi,
    /// HUB75: six colour lines, a row address, CLK, LAT and OE, a bit stream with no commands.
    Hub75,
}

/// The vendor register pages of a DCS controller. While a page other than the user's is selected,
/// every register belongs to it: an init table writes 11h, 21h, 29h and other DCS numbers there.
#[derive(Clone, Copy, PartialEq, Eq, Debug, emu_snap::Snap)]
pub enum Pages {
    None,
    /// Sitronix ST7701S Command2: `FF 77 01 00 00 xx` with bit 4 of xx set selects bank xx & 0Fh,
    /// until it is cleared (esp-iot-solution esp_lcd_st7701_interface.h L20-26; the driver leaves
    /// Command2 before every DCS command, esp_lcd_st7701_rgb.c L214-223)
    Command2,
    /// Solomon SPD2010: `FF 20 10 xx` (esp-iot-solution esp_lcd_spd2010.c,
    /// `vendor_specific_init_default`, which leaves with `FF 20 10 00`)
    Spd2010,
    /// Ilitek ILI9881C: `FF 98 81 xx` (esp-bsp esp_lcd_ili9881c.c L155-294: pages 1..4 hold
    /// registers 10h..3Ch)
    Ili9881,
    /// Jadard JD9165: `30h xx` (the vendor's `esp_lcd_jd9165.c`, `vendor_specific_init_default`,
    /// which writes 11h, 29h and others on pages 01h..0Dh and returns with `30 00`)
    Jd9165,
    /// Jadard JD9365: `E0h xx` (esp-iot-solution esp_lcd_jd9365.c L149-331: page 2 holds
    /// registers 10h..2Bh, page 0 is the user's)
    Jd9365,
}
impl Pages {
    /// The command that selects a page.
    const fn select(self) -> Option<u8> {
        match self { Pages::None => None, Pages::Command2 | Pages::Spd2010 | Pages::Ili9881 => Some(0xff), Pages::Jd9165 => Some(0x30), Pages::Jd9365 => Some(0xe0) }
    }
    /// The page `args` of that command select: `None` while they are not a selection,
    /// `Some(None)` for the user's page.
    fn selected(self, args: &[u8]) -> Option<Option<u8>> {
        let page = |n: u8| (n != 0).then_some(n);
        match (self, args) {
            (Pages::Command2, &[0x77, 0x01, 0x00, 0x00, n]) => Some((n & 0x10 != 0).then_some(n & 0x0f)),
            (Pages::Spd2010, &[0x20, 0x10, n]) | (Pages::Ili9881, &[0x98, 0x81, n]) | (Pages::Jd9165 | Pages::Jd9365, &[n]) => Some(page(n)),
            _ => None,
        }
    }
}

/// The registers that turn a video stream on the glass, besides MADCTL's bits 1 and 0
/// (`PanelSpec::madctl_mask`).
#[derive(Clone, Copy, PartialEq, Eq, Debug, emu_snap::Snap)]
pub enum StreamScan {
    None,
    /// ST7701S: SDIR.SS (bank 0 C7h bit 2) the sources, MADCTL.ML the gates
    /// (esp_lcd_st7701_rgb.c panel_st7701_mirror L322-345)
    St7701,
    /// GC9503: DISPLAY_CTL (B1h) bit 0 (SS) the sources, bit 1 (GS) the gates (datasheet V1.2 p. 156)
    Gc9503,
    /// ST7703: MADCTL.MY the rows (datasheet p. 98; esp_lcd_st7703.c panel_st7703_mirror)
    MadctlMy,
}

/// What distinguishes one controller-and-glass combination from another.
#[derive(Clone, Copy, PartialEq, Eq, Debug, emu_snap::Snap)]
pub struct PanelSpec {
    pub name: &'static str,
    pub controller: Controller,
    pub interface: Interface,
    /// the controller's RAM, in its own (unrotated) orientation
    pub mem_width: usize, pub mem_height: usize,
    /// the part of it the glass shows
    pub x_offset: usize, pub y_offset: usize, pub width: usize, pub height: usize,
    /// RDDID (04h): manufacturer, version, module
    pub id: [u8; 3],
    /// RDID4 (D3h) of the Ilitek parts: the three bytes after its dummy byte, when the chip has it
    pub id4: Option<[u8; 3]>,
    /// The colour filter is BGR: with MADCTL.BGR clear the first colour sent lands on blue.
    pub bgr_glass: bool,
    /// Normally-black glass that needs INVON for true colours.
    pub ips: bool,
    /// Extension registers (B0h..FFh) read back what was written to them.
    pub ext_readback: bool,
    /// The glass is mounted half a turn from the controller's own scan direction (drivers
    /// compensate by mirroring both axes in MADCTL).
    pub upside_down: bool,
    /// The glass's gate lines run the other way than the controller's rows (the module is
    /// mounted with its first gate line at the bottom): drivers compensate with MADCTL.MY alone.
    pub rows_reversed: bool,
    /// The glass's source lines run the other way than the controller's columns: drivers
    /// compensate with MADCTL.MX alone.
    pub cols_reversed: bool,
    /// The glass is mounted a quarter turn from the controller's RAM: it shows the window's rows
    /// as its columns (`width` × `height` of RAM become `height` × `width` on the glass), before
    /// `upside_down` and `rows_reversed` apply. A portrait controller behind a landscape glass.
    pub swap_xy: bool,
    /// Display Function Control (B6h) carries the scan directions: SS (bit 5 of its second
    /// parameter) mirrors the sources, GS (bit 6) the gates (ST7796S, ILI9341, GC9A01).
    pub dfc_scan: bool,
    /// The MADCTL bits the controller has: FCh (MY, MX, MV, ML, BGR, MH) on most, fewer on some;
    /// where it has bits 1 and 0 they flip the picture on the glass, columns and rows.
    pub madctl_mask: u8,
    /// Where a controller that takes a video stream has other scan directions.
    pub stream_scan: StreamScan,
    /// Clocks before the first pixel of a RAMRD: 8 on the Ilitek parts, more on others
    /// (LovyanGFX's `dummy_read_pixel` of each panel class, found on real modules).
    pub ramrd_dummy: u8,
    /// RAMRD answers 16-bit pixels while COLMOD selects them, where the other parts always send
    /// three bytes (ST7796S: LovyanGFX's Panel_ST7796 reads at the depth it writes).
    pub ramrd_16: bool,
    /// An emissive (OLED) panel: no backlight, its luminance follows the display brightness
    /// register (WRDISBV, 51h) of the DCS controllers.
    pub emissive: bool,
    /// WRDISBV after reset: 00h on the CO5300, FFh on the SH8601 (their datasheets).
    pub brightness_reset: u8,
    /// Sitronix ST7789 RAMCTRL (B0h): bit 3 of its second parameter makes 16-bit pixels
    /// little-endian (esp-idf esp_lcd_panel_st7789.c L30, L112-116).
    pub ramctrl_endian: bool,
    /// NV3041A COLMOD: 01h = 16 bits per pixel, 00h = 18 (Arduino_GFX Arduino_NV3041A.h L46-47)
    /// instead of the DCS DBI field.
    pub colmod_nv: bool,
    /// COLMOD 01h selects 16 bits per pixel as well as the DBI field's 101b (Sitronix ST77922:
    /// LCDWIKI's initialisation writes 01h and then sends RGB565, where esp_lcd_st77922 writes 55h).
    pub colmod_01_16: bool,
    /// How the controller selects a page of vendor registers that shadow the DCS commands.
    pub pages: Pages,
    /// The display is on from reset: the glass shows the picture once the controller is out of
    /// sleep, with no DISPON (29h). The EK79007: its esp-iot-solution driver never sends 29h and
    /// reports `disp_on_off` as not supported (`esp_lcd_ek79007.c`, init sequence ending in 11h).
    pub on_at_reset: bool,
    /// The display takes no commands: it shows its RGB stream from power-on, out of sleep and on
    /// (a source/gate driver such as the ST7262, which the boards' firmware never addresses).
    pub awake_at_reset: bool,
}

impl PanelSpec {
    /// A DCS controller on a 4-line serial bus whose glass covers all of its RAM.
    pub const fn dcs(name: &'static str, width: usize, height: usize, id: [u8; 3]) -> PanelSpec {
        PanelSpec { name, controller: Controller::Dcs, interface: Interface::Spi4, mem_width: width, mem_height: height, x_offset: 0, y_offset: 0, width, height,
                    id, id4: None, bgr_glass: false, ips: false, ext_readback: false, upside_down: false, rows_reversed: false, cols_reversed: false, swap_xy: false, dfc_scan: false, madctl_mask: 0xfc, stream_scan: StreamScan::None, ramrd_dummy: 8, ramrd_16: false, emissive: false,
                    brightness_reset: 0, ramctrl_endian: false, colmod_nv: false, colmod_01_16: false, pages: Pages::None, on_at_reset: false, awake_at_reset: false }
    }
    /// The picture's size on the glass, columns × rows: the window's, turned when `swap_xy`.
    pub const fn shown(&self) -> (usize, usize) { if self.swap_xy { (self.height, self.width) } else { (self.width, self.height) } }
    /// The same controller behind a glass of `width` × `height` at (`x`, `y`) of its RAM.
    pub const fn glass(self, name: &'static str, width: usize, height: usize, x: usize, y: usize) -> PanelSpec {
        PanelSpec { name, width, height, x_offset: x, y_offset: y, ..self }
    }
}

/// What `status` reports of a display: the page shows it.
#[derive(Clone, Copy, Debug, Default, PartialEq, emu_snap::Snap)]
pub struct DisplayStatus {
    pub on: bool,
    pub sleeping: bool,
    /// RAM writes started (DCS), or refreshes of the glass (e-paper)
    pub frames: u64,
    pub pixels_written: u64,
    pub resets: u64,
}

/// A display controller as a board carries it.
pub trait Display: Send + emu_snap::Snap {
    fn spec(&self) -> &PanelSpec;

    // ---------------------------------------------------------------- what the glass shows
    /// The picture, RGB565, `spec().width` × `spec().height`: what a person would see, so a
    /// panel that is switched off is black, an e-paper keeps its last picture, a monochrome
    /// glass shows white for lit pixels (the page tints it as the device description says).
    fn frame(&self) -> Vec<u16>;
    /// Bumped whenever `frame()` may have changed.
    fn version(&self) -> u64;
    fn status(&self) -> DisplayStatus;
    /// The controller's RAM for a debug picture: (RGB565 pixels, columns, rows).
    fn gram(&self) -> (Vec<u16>, usize, usize);
    /// A line for the end-of-run report.
    fn report(&self) -> String;
    /// Hardware reset or loss of supply: registers to their power-on values.
    fn reset(&mut self);
    /// The picture stays when the supply goes (e-paper) — the board shows it unpowered.
    fn keeps_picture(&self) -> bool { false }
    /// The controller's supply and reset line as the board has them now: `false` while it is
    /// unpowered or held in reset. Called when that changes, for controllers whose outputs
    /// (a ready line) say so.
    fn set_alive(&mut self, _alive: bool) {}

    // ---------------------------------------------------------------- serial lines
    /// The D/C line: low = command, high = parameter or pixel data. 3-wire, QSPI and I2C
    /// controllers have none and ignore it.
    fn set_dc(&mut self, level: bool);
    fn dc(&self) -> bool;
    /// Chip select went high: a partial word, a QSPI header and the rest of a read are abandoned.
    fn deselect(&mut self);
    /// `bits` clocked in from the master, packed MSB first, with the current D/C level.
    fn write_bits(&mut self, data: &[u8], bits: usize);
    /// One SCLK rising edge with `mosi` on the data line. Returns the level the chip drives on
    /// its output for the following clock, if it is driving it.
    fn clock(&mut self, mosi: bool) -> Option<bool>;
    /// `bits` clocks of a read phase from a hardware SPI master, packed MSB first.
    fn read_bits(&mut self, bits: usize) -> Vec<u8>;
    /// The chip is answering a read: its output pin is driven.
    fn reading(&self) -> bool { false }
    /// The level on the output pin before the next clock.
    fn out_level(&self) -> bool { false }

    // ---------------------------------------------------------------- other lines
    /// A frame from the SoC's parallel RGB interface, RGB565 little-endian, `w` × `h`.
    fn rgb_frame(&mut self, _w: u32, _h: u32, _rgb565: &[u8]) {}
    /// The level of the BUSY output, for controllers that have one.
    fn busy(&self) -> Option<bool> { None }
    /// When (ns) the BUSY output or the picture next changes by itself, where that is known: a
    /// refresh in progress ends.
    fn next_change(&self) -> Option<u64> { None }
    /// The tearing-effect output is on (TEON, 35h, until TEOFF, 34h) and the panel scans:
    /// a board with the TE line wired pulses it once a frame (`te_level`).
    fn tearing(&self) -> bool { false }
    /// Time passes (`now` in ns since power-on): refreshes in progress finish.
    fn advance(&mut self, _now_ns: u64) {}
}
emu_snap::snap_dyn!(dyn Display, dyn Display + Send);

/// How long a frame of the panel's own scan takes, and how long TE stays high in it (the
/// vertical blanking), ns: 60 Hz and 1 ms. Guesses: the drivers checked only wait for an edge.
pub const TE_FRAME_NS: u64 = 16_666_667;
pub const TE_PULSE_NS: u64 = 1_000_000;
/// The TE line of a panel whose output is on, at `now_ns`: high in the first `TE_PULSE_NS` of
/// every frame.
pub fn te_level(now_ns: u64) -> bool { now_ns % TE_FRAME_NS < TE_PULSE_NS }
/// When the TE line next changes after `now_ns`.
pub fn te_next_edge(now_ns: u64) -> u64 {
    let phase = now_ns % TE_FRAME_NS;
    now_ns - phase + if phase < TE_PULSE_NS { TE_PULSE_NS } else { TE_FRAME_NS }
}

/// A model for `spec`, by its controller.
pub fn build(spec: PanelSpec) -> Box<dyn Display> {
    match spec.controller {
        Controller::Dcs => Box::new(Panel::new(spec)),
        Controller::Ssd1306 | Controller::Sh1106 => Box::new(ssd1306::Oled::new(spec)),
        Controller::Ssd16xx => Box::new(ssd1681::Epaper::new(spec)),
        Controller::St7305 => Box::new(st7305::Rlcd::new(spec)),
        Controller::Uc81xx => Box::new(uc81xx::Epaper::new(spec)),
        Controller::It8951 => Box::new(it8951::It8951::new(spec)),
        Controller::Hub75 => Box::new(hub75::Hub75Panel::single(spec.name, hub75::ShiftDriver::Generic, spec.width, spec.height)),
    }
}

/// Every spec the chip directories define, for selection by name.
pub fn specs() -> Vec<PanelSpec> {
    let mut v = vec![ILI9342C, ILI9342E, ILI9342C_TN, ST7735S_80X160, st7735s::ST7735S_128X128];
    for list in [ek79007::SPECS, hx8394::SPECS, hi8561::SPECS, st7102::SPECS, st7121::SPECS, st7123::SPECS, ili9881c::SPECS, jd9165::SPECS, jd9365::SPECS, jd9853::SPECS, st7703::SPECS, st7789::SPECS, st7796::SPECS, gc9a01::SPECS, gc9d01n::SPECS, ili9341::SPECS, gc9107::SPECS, co5300::SPECS, sh8601::SPECS, st77916::SPECS,
                 axs15231b::SPECS, nv3023::SPECS, nv3030b::SPECS, nv3041a::SPECS, rm67162::SPECS, spd2010::SPECS, st7701s::SPECS, st7262::SPECS, st77922::SPECS, gc9309na::SPECS, gc9503::SPECS, ssd1306::SPECS, ssd1681::SPECS, st7305::SPECS, uc81xx::SPECS, it8951::SPECS] {
        v.extend_from_slice(list);
    }
    v
}
/// A spec by its name, case ignored (`c` and `e` are accepted for the two ILI9342).
pub fn spec_named(name: &str) -> Option<PanelSpec> {
    let name = match name.to_ascii_lowercase().as_str() { "c" => "ili9342c".to_string(), "e" => "ili9342e".to_string(), other => other.to_string() };
    specs().into_iter().find(|s| s.name.eq_ignore_ascii_case(&name))
}

/// RGB565 from 8-bit channels.
pub(crate) fn rgb565(r: u8, g: u8, b: u8) -> u16 { ((r as u16 & 0xf8) << 8) | ((g as u16 & 0xfc) << 3) | (b as u16 >> 3) }

/// Bits packed MSB first, one at a time.
pub(crate) fn bits_of(data: &[u8], bits: usize) -> impl Iterator<Item = bool> + '_ {
    (0..bits.min(data.len() * 8)).map(move |i| data[i / 8] & (0x80 >> (i % 8)) != 0)
}

#[cfg(test)]
pub(crate) mod test_util {
    use super::Display;
    /// A command with its parameters the way a 4-wire master sends them: D/C low for the
    /// command byte, high for the rest.
    pub fn cmd(p: &mut dyn Display, c: u8, params: &[u8]) {
        p.set_dc(false); p.write_bits(&[c], 8); p.set_dc(true);
        if !params.is_empty() { p.write_bits(params, params.len() * 8); }
    }
    /// A command as esp_lcd sends it to a QSPI panel: one transfer with the 32-bit header
    /// (`opcode << 24 | cmd << 8`), chip select kept low, one with the parameters, then
    /// chip select released (esp-idf esp_lcd_panel_io_spi.c, panel_io_spi_tx_param).
    pub fn qspi(p: &mut dyn Display, opcode: u8, c: u8, params: &[u8]) {
        p.write_bits(&[opcode, 0, c, 0], 32);
        if !params.is_empty() { p.write_bits(params, params.len() * 8); }
        p.deselect();
    }
    /// Nine-bit 3-wire words: D/C bit, then the byte.
    pub fn cmd3(p: &mut dyn Display, c: u8, params: &[u8]) {
        let word = |p: &mut dyn Display, dc: bool, b: u8| { p.clock(dc); for i in 0..8 { p.clock(b & (0x80 >> i) != 0); } };
        word(p, false, c);
        for &b in params { word(p, true, b); }
        p.deselect();
    }

    /// How a driver reaches the panel.
    #[derive(Clone, Copy)]
    pub enum Wire { Spi4, Qspi }
    pub fn send(p: &mut dyn Display, wire: Wire, c: u8, params: &[u8]) {
        match wire { Wire::Spi4 => cmd(p, c, params), Wire::Qspi => qspi(p, 0x02, c, params) }
    }
    /// The esp_lcd vendor drivers' bring-up: panel_reset without a reset pin (SWRESET),
    /// panel_init (SLPOUT where the driver sends it, MADCTL, COLMOD, the vendor table), then
    /// what the application calls: invert_color when `invert`, disp_on_off(true).
    pub fn esp_lcd_bringup(p: &mut dyn Display, wire: Wire, slpout: bool, madctl: u8, colmod: u8, table: &[(u8, &[u8])], invert: bool) {
        send(p, wire, 0x01, &[]);
        if slpout { send(p, wire, 0x11, &[]); }
        send(p, wire, 0x36, &[madctl]);
        send(p, wire, 0x3a, &[colmod]);
        for &(c, params) in table { send(p, wire, c, params); }
        send(p, wire, if invert { 0x21 } else { 0x20 }, &[]);
        send(p, wire, 0x29, &[]);
    }
    /// esp_lcd's draw_bitmap: CASET / RASET with the exclusive end minus one, the gap added,
    /// then RAMWR (opcode 32h on QSPI).
    pub fn draw_bitmap(p: &mut dyn Display, wire: Wire, gap: (u16, u16), x: (u16, u16), y: (u16, u16), color: &[u8]) {
        let (xs, xe, ys, ye) = (x.0 + gap.0, x.1 + gap.0 - 1, y.0 + gap.1, y.1 + gap.1 - 1);
        send(p, wire, 0x2a, &[(xs >> 8) as u8, xs as u8, (xe >> 8) as u8, xe as u8]);
        send(p, wire, 0x2b, &[(ys >> 8) as u8, ys as u8, (ye >> 8) as u8, ye as u8]);
        match wire { Wire::Spi4 => cmd(p, 0x2c, color), Wire::Qspi => qspi(p, 0x32, 0x2c, color) }
    }
    /// A bit-banged read the way LovyanGFX's autodetect and M5GFX clock one: the command with
    /// D/C low, `dummy` clocks, then `bits` sampled before each rising edge (MSB first).
    pub fn bitbang_read(p: &mut dyn Display, c: u8, dummy: usize, bits: usize) -> u32 {
        p.deselect();
        p.set_dc(false);
        let mut level = false;
        for i in 0..8 { if let Some(l) = p.clock(c & (0x80 >> i) != 0) { level = l; } }
        p.set_dc(true);
        for _ in 0..dummy { if let Some(l) = p.clock(false) { level = l; } }
        let mut v = 0u32;
        for _ in 0..bits { v = (v << 1) | level as u32; if let Some(l) = p.clock(false) { level = l; } }
        p.deselect();
        v
    }
    /// LovyanGFX autodetect `_read_panel_id` (LGFX_AutoDetect_ESP32_all.hpp L716-741): a read
    /// with one dummy clock, four bytes, the first one read in the low byte.
    pub fn lgfx_panel_id(p: &mut dyn Display, c: u8) -> u32 { bitbang_read(p, c, 1, 32).swap_bytes() }
}
