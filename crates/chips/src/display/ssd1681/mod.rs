//! Solomon Systech SSD16xx e-paper drivers — SSD1681 (200 × 200), SSD1680 (176 × 296), SSD1683
//! (400 × 300), SSD1677 (800 × 480) and the older SSD1608 / IL3820 class — one model (`Epaper`),
//! the variant set by the spec: RAM size and how X addresses are counted.
//!
//! Two 1-bit RAMs, written through a window (44h, 45h) and address counters (4Eh, 4Fh) that
//! move as the data entry mode says (11h: ID[1:0] the X / Y directions, AM whether X or Y moves
//! first; reset 03h): 24h writes the black-and-white RAM (1 = white), 26h the red one (on a
//! black-and-white glass the previous picture, used by differential refresh). The glass
//! changes only on Master Activation (20h) when the sequence set by Display Update Control 2
//! (22h) includes the display stage (bit 2): BUSY is high for the length of the sequence, and
//! the picture is taken from the BW RAM as Display Update Control 1 (21h, BW option in bits
//! 3..0: normal, 0100 bypass as 0, 1000 inverse) says. SWRESET (12h) puts the registers back
//! (RAM kept) with BUSY high; Deep Sleep (10h 01h / 11h) keeps BUSY high until a hardware
//! reset (SSD1681 datasheet Rev 0.13, command table: 10h, 11h, 12h, 20h, 21h, 22h, 24h; esp-bsp
//! esp_lcd_ssd1681_commands.h L14-49). The picture stays when the supply goes.
//!
//! Driver Output Control (01h) sets the gate scan: with TB (bit 0 of its third parameter) the
//! scan runs from the last gate to the first, so RAM row 0 is the bottom of the glass (esp-bsp
//! clears it and writes Y upwards, esp_lcd_ssd1681_commands.h L15; the Waveshare
//! ESP32-S3-ePaper-1.54 factory firmware draws upright only with TB set, Y written downwards,
//! as seen running it here). GD and SM are not modelled.
//!
//! X addresses are bytes of eight pixels, the most significant bit leftmost (esp-bsp
//! epaper_set_area L174-185, xiaozhi epd_display.cc EPD_SetWindows); the SSD1677 takes them in
//! pixels as two bytes (LovyanGFX Panel_SSD1677.inl L294-312).
//!
//! Guesses, listed in the README: how long a refresh keeps BUSY high (2 s for a sequence with
//! the clock enable and display mode 1, i.e. a full refresh; 0.6 s for display mode 2 or a bare
//! display stage, the partial refreshes; 2 ms for SWRESET and sequences without the display
//! stage), and the look of a full refresh — the old picture inverted, black, white, then the
//! new one, a quarter of the time each; a partial refresh changes the picture at its end. A
//! tri-colour glass shows its red RAM as black-and-white panels do: not at all.
use super::{Controller, Display, DisplayStatus, Interface, PanelSpec};

const BASE: PanelSpec = PanelSpec { controller: Controller::Ssd16xx, interface: Interface::Spi4, ..PanelSpec::dcs("SSD1681", 200, 200, [0; 3]) };
/// 200 × 200 (datasheet: 200 source and 200 gate outputs; esp-bsp esp_lcd_panel_ssd1681.c L27).
pub const SSD1681: PanelSpec = BASE;
/// 176 sources × 296 gates; the common 2.9" glass uses 128 of the sources.
pub const SSD1680: PanelSpec = PanelSpec { name: "SSD1680", mem_width: 176, mem_height: 296, width: 176, height: 296, ..BASE };
pub const SSD1680_128X296: PanelSpec = SSD1680.glass("SSD1680-128x296", 128, 296, 0, 0);
/// 400 × 300.
pub const SSD1683: PanelSpec = PanelSpec { name: "SSD1683", mem_width: 400, mem_height: 300, width: 400, height: 300, ..BASE };
/// 800 × 480, X counted in pixels (LovyanGFX Panel_SSD1677.hpp L30).
pub const SSD1677: PanelSpec = PanelSpec { name: "SSD1677", mem_width: 800, mem_height: 480, width: 800, height: 480, ..BASE };
/// The 128 × 296 glass of the maza-ai boards, driven with the older SSD1608-class commands
/// (xiaozhi maza-ai/esp32-s3/config.h L41; which IC it is stays unverified).
pub const SSD16XX_128X296: PanelSpec = PanelSpec { name: "SSD16xx-128x296", mem_width: 128, mem_height: 296, width: 128, height: 296, ..BASE };

pub const SPECS: &[PanelSpec] = &[SSD1681, SSD1680, SSD1680_128X296, SSD1683, SSD1677, SSD16XX_128X296];

const NS_PER_MS: u64 = 1_000_000;

/// A refresh in progress.
#[derive(Clone, emu_snap::Snap)]
struct Refresh { start: u64, end: u64, full: bool, to: Vec<u8> }

#[derive(emu_snap::Snap)]
pub struct Epaper {
    pub spec: PanelSpec,
    /// the two RAMs, row-major, `mem_width / 8` bytes a row
    pub bw: Vec<u8>, pub red: Vec<u8>,
    /// what the glass shows, in the same layout
    pub shown: Vec<u8>,
    x: usize, y: usize, xs: usize, xe: usize, ys: usize, ye: usize,
    pub entry: u8, pub ctrl1: u8, pub ctrl2: u8,
    /// 01h TB: the gates scan from the last one
    pub gate_tb: bool,
    cmd: u8, args: Vec<u8>,
    /// the RAM data bytes go to: 24h or 26h
    target: Option<u8>,
    pub deep_sleep: bool,
    busy_until: u64,
    refresh: Option<Refresh>,
    now: u64,
    pub dc: bool, shift: u8, nbits: u8,
    version: u64, pub refreshes: u64, resets: u64, writes: u64,
}

impl Epaper {
    pub fn new(spec: PanelSpec) -> Self {
        let n = spec.mem_width.div_ceil(8) * spec.mem_height;
        let mut e = Epaper { spec, bw: vec![0xff; n], red: vec![0x00; n], shown: vec![0xff; n], x: 0, y: 0, xs: 0, xe: 0, ys: 0, ye: 0, entry: 3, ctrl1: 0, ctrl2: 0xff, gate_tb: false,
                             cmd: 0, args: Vec::new(), target: None, deep_sleep: false, busy_until: 0, refresh: None, now: 0, dc: true, shift: 0, nbits: 0,
                             version: 0, refreshes: 0, resets: 0, writes: 0 };
        e.reset_registers();
        e
    }
    fn bytes_per_row(&self) -> usize { self.spec.mem_width.div_ceil(8) }
    fn x_in_pixels(&self) -> bool { self.spec.name.starts_with("SSD1677") }
    fn reset_registers(&mut self) {
        let (bpr, h) = (self.bytes_per_row(), self.spec.mem_height);
        self.x = 0; self.y = 0; self.xs = 0; self.xe = bpr - 1; self.ys = 0; self.ye = h - 1;
        self.entry = 3; self.ctrl1 = 0; self.ctrl2 = 0xff; self.gate_tb = false; self.target = None; self.args.clear();
    }
    pub fn busy_now(&self) -> bool { self.deep_sleep || self.now < self.busy_until || self.refresh.is_some() }

    fn command(&mut self, b: u8) {
        if self.deep_sleep { return; }                // the interface is off until a hardware reset
        self.cmd = b; self.args.clear(); self.target = None;
        match b {
            0x12 => { self.reset_registers(); self.busy_until = self.now + 2 * NS_PER_MS; }
            0x20 => self.activate(),
            0x24 | 0x26 => self.target = Some(b),
            _ => {}
        }
    }
    fn parameter(&mut self, b: u8) {
        if self.deep_sleep { return; }
        if self.target.is_some() { return self.ram_byte(b); }
        self.args.push(b);
        let a = &self.args;
        let word = |i: usize| a[i] as usize | (a[i + 1] as usize) << 8;
        let pixels = self.x_in_pixels();
        match (self.cmd, a.len()) {
            (0x01, 3) => self.gate_tb = b & 0x01 != 0,
            (0x10, 1) => if b & 0x03 != 0 { self.deep_sleep = true; },
            (0x11, 1) => self.entry = b & 0x07,
            (0x21, 1) => self.ctrl1 = b,
            (0x22, 1) => self.ctrl2 = b,
            (0x44, 2) if !pixels => { self.xs = a[0] as usize; self.xe = a[1] as usize; }
            (0x44, 4) if pixels => { self.xs = word(0) / 8; self.xe = word(2) / 8; }
            (0x45, 4) => { self.ys = word(0); self.ye = word(2); }
            (0x4e, 1) if !pixels => self.x = b as usize,
            (0x4e, 2) if pixels => self.x = word(0) / 8,
            (0x4f, 2) => self.y = word(0),
            _ => {}
        }
    }
    /// A data byte into the selected RAM, then the counters move as 11h says.
    fn ram_byte(&mut self, b: u8) {
        let bpr = self.bytes_per_row();
        if self.x < bpr && self.y < self.spec.mem_height {
            let i = self.y * bpr + self.x;
            if self.target == Some(0x24) { self.bw[i] = b } else { self.red[i] = b }
        }
        self.writes += 1;
        let (xinc, yinc, ymoves) = (self.entry & 1 != 0, self.entry & 2 != 0, self.entry & 4 != 0);
        // the end of a window is its last address in the direction of travel
        let step = |v: &mut usize, start: usize, end: usize, inc: bool| -> bool {
            if *v == end { *v = start; true } else { *v = if inc { v.wrapping_add(1) } else { v.wrapping_sub(1) }; false }
        };
        if ymoves {
            if step(&mut self.y, self.ys, self.ye, yinc) { step(&mut self.x, self.xs, self.xe, xinc); }
        } else if step(&mut self.x, self.xs, self.xe, xinc) {
            step(&mut self.y, self.ys, self.ye, yinc);
        }
    }
    /// Master Activation: the sequence of 22h.
    fn activate(&mut self) {
        let seq = self.ctrl2;
        if seq & 0x04 == 0 { self.busy_until = self.now + 2 * NS_PER_MS; return; }
        let full = seq & 0x80 != 0 && seq & 0x08 == 0;
        let to: Vec<u8> = match self.ctrl1 & 0x0f {
            0x04 => vec![0x00; self.bw.len()],
            0x08 => self.bw.iter().map(|b| !b).collect(),
            _ => self.bw.clone(),
        };
        let len = if full { 2000 } else { 600 } * NS_PER_MS;
        self.refresh = Some(Refresh { start: self.now, end: self.now + len, full, to });
        self.busy_until = self.now + len;
        self.version += 1;
    }
    fn phase(&self) -> Option<(usize, &Refresh)> {
        let r = self.refresh.as_ref()?;
        let q = ((self.now - r.start) * 4 / (r.end - r.start).max(1)) as usize;
        Some((q.min(3), r))
    }
}

impl Display for Epaper {
    fn spec(&self) -> &PanelSpec { &self.spec }
    fn frame(&self) -> Vec<u16> {
        let sp = &self.spec;
        let bpr = self.bytes_per_row();
        let (src, fill): (&[u8], Option<u16>) = match self.phase() {
            Some((0, r)) if r.full => (&self.shown, Some(1)),      // the old picture inverted
            Some((1, r)) if r.full => (&self.shown, Some(0)),
            Some((2, r)) if r.full => (&self.shown, Some(0xffff)),
            _ => (&self.shown, None),
        };
        let mut out = Vec::with_capacity(sp.width * sp.height);
        for y in 0..sp.height {
            for x in 0..sp.width {
                // TB (01h bit 0 of the third byte) scans the gates from the other end; a glass whose
                // first gate line is at the bottom (`rows_reversed`) shows the rows the other way too
                let row = if self.gate_tb != sp.rows_reversed { sp.mem_height - 1 - (y + sp.y_offset) } else { y + sp.y_offset };
                let col = x + sp.x_offset;
                let white = src.get(row * bpr + col / 8).is_some_and(|b| b & (0x80 >> (col % 8)) != 0);
                out.push(match fill { Some(1) => if white { 0 } else { 0xffff }, Some(f) => f, None => if white { 0xffff } else { 0 } });
            }
        }
        out
    }
    fn version(&self) -> u64 { self.version }
    fn status(&self) -> DisplayStatus { DisplayStatus { on: !self.deep_sleep, sleeping: self.deep_sleep, frames: self.refreshes, pixels_written: self.writes * 8, resets: self.resets } }
    fn gram(&self) -> (Vec<u16>, usize, usize) {
        let (w, h, bpr) = (self.spec.mem_width, self.spec.mem_height, self.bytes_per_row());
        let px = (0..h).flat_map(|r| (0..w).map(move |c| (r, c))).map(|(r, c)| if self.bw[r * bpr + c / 8] & (0x80 >> (c % 8)) != 0 { 0xffff } else { 0 }).collect();
        (px, w, h)
    }
    fn report(&self) -> String {
        format!("{} refreshes, {} RAM bytes written, {} resets; deep sleep {}, busy {}", self.refreshes, self.writes, self.resets, self.deep_sleep, self.busy_now())
    }
    /// The RESET pin: registers and the deep sleep go, the RAM and the picture stay.
    fn reset(&mut self) { self.resets += 1; self.deep_sleep = false; self.refresh = None; self.busy_until = 0; self.reset_registers(); self.version += 1; }
    fn keeps_picture(&self) -> bool { true }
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
    fn busy(&self) -> Option<bool> { Some(self.busy_now()) }
    fn next_change(&self) -> Option<u64> {
        // a refresh shows its quarters as it goes (`phase`)
        let quarter = self.refresh.as_ref().map(|r| { let q = (r.end - r.start).max(1); (1..=4).map(|k| r.start + (q * k).div_ceil(4)).find(|&t| t > self.now).unwrap_or(r.end) });
        quarter.into_iter().chain((self.now < self.busy_until).then_some(self.busy_until)).min()
    }
    fn advance(&mut self, now_ns: u64) {
        let before = self.phase().map(|(q, _)| q);
        self.now = self.now.max(now_ns);
        if let Some(r) = &self.refresh {
            if self.now >= r.end {
                let r = self.refresh.take().unwrap();
                self.shown = r.to;
                self.refreshes += 1;
                self.version += 1;
                return;
            }
        }
        if self.phase().map(|(q, _)| q) != before { self.version += 1; }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::display::test_util::cmd;

    const MS: u64 = NS_PER_MS;
    /// esp-bsp panel_epaper_wait_busy: poll BUSY, the time passing meanwhile.
    fn wait_busy(e: &mut Epaper) -> u64 {
        let start = e.now;
        while e.busy() == Some(true) { let t = e.now + MS; e.advance(t); assert!(e.now - start < 10_000 * MS, "BUSY never fell"); }
        e.now - start
    }

    #[test]
    fn esp_bsp_init_draw_and_refresh() {
        let mut e = Epaper::new(SSD1681);
        // epaper_panel_init L388-415
        cmd(&mut e, 0x12, &[]);
        assert_eq!(e.busy(), Some(true));
        wait_busy(&mut e);
        cmd(&mut e, 0x01, &[0xc7, 0x00, 0x00]);
        cmd(&mut e, 0x3c, &[0x01]);
        cmd(&mut e, 0x18, &[0x80]);
        cmd(&mut e, 0x22, &[0xb1]);
        cmd(&mut e, 0x3f, &[0x07]);
        cmd(&mut e, 0x20, &[]);
        assert!(wait_busy(&mut e) < 10 * MS, "loading the LUT does not refresh the glass");
        // epaper_panel_draw_bitmap(0, 0, 16, 2): window, cursor, entry mode 3, then the BW RAM (L462-512)
        cmd(&mut e, 0x44, &[0, 1]);
        cmd(&mut e, 0x45, &[0, 0, 1, 0]);
        cmd(&mut e, 0x4e, &[0]);
        cmd(&mut e, 0x4f, &[0, 0]);
        cmd(&mut e, 0x11, &[0x03]);
        cmd(&mut e, 0x24, &[0x7f, 0xff, 0xff, 0xfe]);
        assert_eq!(e.frame()[0], 0xffff, "nothing shows before the refresh");
        // epaper_panel_refresh_screen L223-242: 21h without inversion, 22h CFh (display mode 2), 20h
        cmd(&mut e, 0x21, &[0x00]);
        cmd(&mut e, 0x22, &[0xcf]);
        cmd(&mut e, 0x20, &[]);
        let t = wait_busy(&mut e);
        assert!((500 * MS..1000 * MS).contains(&t), "a partial refresh takes {t} ns");
        let f = e.frame();
        assert_eq!((f[0], f[1], f[200 + 15], f[200 + 14]), (0, 0xffff, 0, 0xffff));
        assert_eq!(e.refreshes, 1);
        // deep sleep: BUSY stays high until the reset pin
        cmd(&mut e, 0x10, &[0x01]);
        assert_eq!(e.busy(), Some(true));
        e.reset();
        assert_eq!((e.busy(), e.frame()[0]), (Some(false), 0), "the picture survives the reset");
    }

    #[test]
    fn a_full_refresh_flashes_and_takes_longer() {
        let mut e = Epaper::new(SSD16XX_128X296);
        // xiaozhi epd_display.cc EPD_Init / EPD_Display: 01h, 11h 03h, the window, 24h, 22h C4h, 20h
        cmd(&mut e, 0x01, &[0x27, 0x01, 0x00]);
        cmd(&mut e, 0x11, &[0x03]);
        cmd(&mut e, 0x44, &[0, 15]);
        cmd(&mut e, 0x45, &[0, 0, 0x27, 0x01]);
        cmd(&mut e, 0x4e, &[0]);
        cmd(&mut e, 0x4f, &[0, 0]);
        let mut image = vec![0xffu8; 16 * 296];
        image[16 * 295 + 15] = 0xfe;                     // the bottom right pixel black
        cmd(&mut e, 0x24, &image);
        cmd(&mut e, 0x22, &[0xc4]);
        cmd(&mut e, 0x20, &[]);
        e.advance(e.now + 750 * MS);
        assert_eq!(e.frame()[0], 0, "second quarter of a full refresh: black");
        e.advance(e.now + 500 * MS);
        assert_eq!(e.frame()[0], 0xffff, "third quarter: white");
        let t = 1250 * MS + wait_busy(&mut e);
        assert!(t >= 2000 * MS);
        assert_eq!(e.frame()[128 * 296 - 1], 0);
    }

    #[test]
    fn tb_reverses_the_gate_scan() {
        let mut e = Epaper::new(SSD1681);
        cmd(&mut e, 0x01, &[0xc7, 0x00, 0x01]);
        // entry 01h: X up, Y down from row 199; the first byte written lands on RAM row 199
        cmd(&mut e, 0x11, &[0x01]);
        cmd(&mut e, 0x44, &[0, 24]); cmd(&mut e, 0x45, &[199, 0, 0, 0]);
        cmd(&mut e, 0x4e, &[0]); cmd(&mut e, 0x4f, &[199, 0]);
        cmd(&mut e, 0x24, &[0x7f]);
        cmd(&mut e, 0x22, &[0xf7]); cmd(&mut e, 0x20, &[]);
        wait_busy(&mut e);
        assert_eq!(e.frame()[0], 0, "RAM row 199 is the top of the glass");
    }

    #[test]
    fn ssd1677_counts_x_in_pixels_and_y_down() {
        let mut e = Epaper::new(SSD1677);
        // Panel_SSD1677.inl L292-312: entry 01h (X up, Y down), Y window from the bottom row
        cmd(&mut e, 0x11, &[0x01]);
        cmd(&mut e, 0x44, &[0, 0, 15, 0]);
        cmd(&mut e, 0x45, &[0xdf, 0x01, 0xde, 0x01]);
        cmd(&mut e, 0x4e, &[0, 0]);
        cmd(&mut e, 0x4f, &[0xdf, 0x01]);
        cmd(&mut e, 0x24, &[0x00, 0x00, 0x00, 0x0f]);
        assert_eq!((e.bw[479 * 100], e.bw[479 * 100 + 1], e.bw[478 * 100], e.bw[478 * 100 + 1]), (0, 0, 0, 0x0f));
    }
}
