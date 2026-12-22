//! The UltraChip UC81xx class of e-paper controllers and the parts that copy its command set —
//! the Fitipower JD79653A of the GDEW0154M09 (M5Stack Core Ink), the Solomon SSD2677 (Seeed
//! reTerminal Sticky, second panel version) and SSD2683 (Zectrix Note 4) — one model (`Epaper`),
//! the variant chosen by the spec's name.
//!
//! Commands with a D/C line (UC8151D datasheet's command table, which the JD79653A drivers
//! follow): Panel Setting (00h: REG bit 5 takes the waveform from the LUT registers instead of
//! OTP, KW/R bit 4 black-and-white mode, UD bit 3 and SHL bit 2 the gate and source scan
//! directions, RST_N bit 0 a soft reset when clear), Power OFF (02h) and ON (04h), Deep Sleep
//! (07h with the check code A5h), Data Start Transmission 1 and 2 (10h, 13h), Display Refresh
//! (12h), the LUT registers (20h..24h), Temperature Sensor (40h, read back), VCOM and Data
//! Interval (50h: DDX[0] in bit 4 sets the data polarity), Resolution (61h), Revision (70h, read
//! back), Partial Window (90h) and Partial In / Out (91h, 92h). BUSY_N is low while the
//! controller works.
//!
//! The two data RAMs: in black-and-white mode (KW/R set) 10h takes the old picture and 13h the
//! new one, which a refresh puts on the glass; in black-white-red mode (KW/R clear) 10h holds
//! the black-and-white picture and 13h the red plane, which a black-and-white glass does not
//! show. With DDX[0] set (the default) a 1 is white. Inside Partial In the data fill the window
//! of 90h row by row and a refresh changes only that window (GxEPD2_154_M09.cpp `_setPartialRamArea`,
//! M5GFX Panel_GDEW0154M09.inl `_exec_transfer`: HRST and HRED one byte each in pixels, the low
//! three bits ignored, VRST and VRED two bytes each, then PT_SCAN).
//!
//! The SSD2677 has two bits per pixel in 10h (Seeed seeed_epaper `driver/ssd2677.c`, which packs
//! a monochrome byte into 2-bit pairs, 1 → 11b, and a differential frame as old bit then new
//! bit), two bytes for a horizontal address in 61h, answers 07h to 70h (`epaper_panel.c`
//! `kSsd2677ChipId`) and picks a waveform by the temperature forced with E6h then A5h.
//!
//! The SSD2683 is driven the same way (Zectrix's `zectrix_epd.cc` and xiaozhi's board code, pinned
//! in its README): 00h, E9h 01h to select the OTP waveform, 40h read back over the data line
//! turned around, E0h 02h, E6h with a temperature, A5h, 10h with two bits a pixel (a full frame
//! 00b black and 01b white, a partial one old bit then new bit), 04h, 12h 00h, 02h 00h; its
//! partial window is 83h (X start, X end, Y start, Y end, two bytes each, then 01h), the data and
//! the refresh covering it. xiaozhi also sends SSD16xx-style 44h/45h/4Eh/4Fh windows for the whole
//! glass, which the model ignores. Zectrix's external-waveform and 16-grey modes (01h, 06h, 20h
//! LUTs, several passes) are taken as black and white by the new bit.
//!
//! Guesses, listed in the chips' READMEs: the busy times (JD79653A: PON 206 ms, POF 62 ms, a
//! refresh with the OTP waveform 924 ms — the times GxEPD2 measured, GxEPD2_154_M09.h L28-31 —
//! and with the register waveform 20 ms per frame of the VCOM LUT read as groups of seven bytes,
//! the four phase lengths in bytes 1..4 and the repeat count in byte 5, plus 85 ms, which gives
//! GxEPD2's 924 and 324 ms for its two LUTs; SSD2677: PON 100 ms, POF 50 ms, a refresh 1.5 s
//! with a four-level waveform and 0.4 s with the normal one); the SSD2677's waveforms: at a
//! forced temperature with bit 7 set (below 0 °C: the slots the driver chooses for full and
//! four-level refreshes) a 2-bit code is a grey level (00b black, 10b dark, 01b light, 11b
//! white, the order of `gray4_nibble_to_ssd2677_pixel`), otherwise the old and the new pixel,
//! the new one shown; BUSY_N stays high in deep sleep; the glass changes at the end of a
//! refresh, without the flashing of a full one.
use super::{Controller, Display, DisplayStatus, Interface, PanelSpec};

const NS_PER_MS: u64 = 1_000_000;

/// What distinguishes the parts of the class.
#[derive(Clone, Copy, Debug, emu_snap::Snap)]
struct Variant {
    /// bits per pixel in the data RAMs
    bpp: usize,
    /// bytes of a horizontal address in 61h and 90h
    h_bytes: usize,
    /// what 70h answers, first byte first
    rev: &'static [u8],
    /// Display Refresh takes a parameter and starts with it
    drf_param: bool,
    pon_ms: u64, pof_ms: u64,
    /// a forced temperature with bit 7 set selects the four-grey waveform (SSD2677)
    grey_by_temp: bool,
    /// the partial window is 83h, the last byte turning partial mode on (SSD2683)
    window_83: bool,
}

const JD79653A: Variant = Variant { bpp: 1, h_bytes: 1, rev: &[0x00, 0x00, 0xf0, 0x00], drf_param: false, pon_ms: 206, pof_ms: 62, grey_by_temp: false, window_83: false };
const SSD2677: Variant = Variant { bpp: 2, h_bytes: 2, rev: &[0x07], drf_param: true, pon_ms: 100, pof_ms: 50, grey_by_temp: true, window_83: false };
/// No driver reads its revision (70h answers nothing here).
const SSD2683: Variant = Variant { bpp: 2, h_bytes: 2, rev: &[], drf_param: true, pon_ms: 100, pof_ms: 50, grey_by_temp: false, window_83: true };

const BASE: PanelSpec = PanelSpec { controller: Controller::Uc81xx, interface: Interface::Spi4, ..PanelSpec::dcs("GDEW0154M09", 200, 200, [0; 3]) };
/// Good Display GDEW0154M09: 200 × 200 behind a JD79653A (GxEPD2_154_M09.h L5-6, L23-25). Its
/// revision read (70h) answers 00h 00h F0h 00h, the ID M5GFX's Core Ink autodetect takes for this
/// panel (M5GFX M5GFX.cpp 0.2.10 L796-801: 0x00F00000 masked with 0xFFFF00FF; a 2023 lot reads
/// 0x00F01600).
pub const GDEW0154M09: PanelSpec = BASE;
/// Solomon SSD2677 behind the 3.97" 800 × 480 glass of the reTerminal Sticky (`ssd2677.c`
/// SSD2677_WIDTH / HEIGHT).
pub const SSD2677_800X480: PanelSpec = PanelSpec { name: "SSD2677", mem_width: 800, mem_height: 480, width: 800, height: 480, ..BASE };

/// Solomon SSD2683 behind the 4.2" 400 × 300 glass of the Zectrix Note 4 (`zectrix_epd.h`
/// ZECTRIX_EPD_PANEL_WIDTH / HEIGHT, xiaozhi's config.h).
pub const SSD2683_400X300: PanelSpec = PanelSpec { name: "SSD2683", mem_width: 400, mem_height: 300, width: 400, height: 300, ..BASE };

pub const SPECS: &[PanelSpec] = &[GDEW0154M09, SSD2677_800X480, SSD2683_400X300];

fn variant(spec: &PanelSpec) -> Variant {
    if spec.name.starts_with("SSD2677") { SSD2677 } else if spec.name.starts_with("SSD2683") { SSD2683 } else { JD79653A }
}

/// A refresh in progress: the picture it ends with, and the rows and byte columns it covers.
#[derive(Clone, emu_snap::Snap)]
struct Refresh { end: u64, rows: (usize, usize), cols: (usize, usize) }

#[derive(emu_snap::Snap)]
pub struct Epaper {
    pub spec: PanelSpec,
    variant: Variant,
    /// the RAMs of 10h and 13h, row-major, `mem_width * bpp / 8` bytes a row
    pub dtm1: Vec<u8>, pub dtm2: Vec<u8>,
    /// what the glass shows, a grey level per pixel (0 black, 255 white), RAM order
    pub shown: Vec<u8>,
    pub psr: u8, pub cdi: u8,
    /// 90h: rows and byte columns, inclusive
    window: (usize, usize, usize, usize),
    pub partial: bool,
    pub power: bool,
    pub deep_sleep: bool,
    /// the VCOM LUT (20h), for the length of a refresh with the register waveform
    lut_vcom: Vec<u8>,
    /// temperature forced with E6h (and latched with A5h), when one is
    forced_temp: Option<u8>,
    pending_temp: u8,
    /// what the sensor reads, °C
    pub temperature: u8,
    cmd: u8, args: Vec<u8>,
    /// where the next data byte of 10h / 13h goes
    pos: usize,
    out: Vec<u8>, out_pos: usize,
    busy_until: u64,
    refresh: Option<Refresh>,
    now: u64,
    pub dc: bool, shift: u8, nbits: u8,
    version: u64, pub refreshes: u64, resets: u64, writes: u64,
}

impl Epaper {
    pub fn new(spec: PanelSpec) -> Self {
        let variant = variant(&spec);
        let n = spec.mem_width * variant.bpp / 8 * spec.mem_height;
        let mut e = Epaper { spec, variant, dtm1: vec![0xff; n], dtm2: vec![0xff; n], shown: vec![0xff; spec.mem_width * spec.mem_height],
                             psr: 0, cdi: 0, window: (0, 0, 0, 0), partial: false, power: false, deep_sleep: false, lut_vcom: Vec::new(),
                             forced_temp: None, pending_temp: 0, temperature: 25, cmd: 0, args: Vec::new(), pos: 0, out: Vec::new(), out_pos: 0,
                             busy_until: 0, refresh: None, now: 0, dc: true, shift: 0, nbits: 0, version: 0, refreshes: 0, resets: 0, writes: 0 };
        e.reset_registers();
        e
    }
    fn bytes_per_row(&self) -> usize { self.spec.mem_width * self.variant.bpp / 8 }
    fn reset_registers(&mut self) {
        // UC8151D reset values: PSR 0Fh (OTP waveform, black-white-red, both scans normal), CDI D7h
        self.psr = 0x0f; self.cdi = 0xd7; self.partial = false; self.power = false;
        self.window = (0, self.spec.mem_height - 1, 0, self.bytes_per_row() - 1);
        self.lut_vcom.clear(); self.forced_temp = None; self.args.clear(); self.out.clear(); self.cmd = 0;
    }
    pub fn busy_now(&self) -> bool { self.now < self.busy_until || self.refresh.is_some() }
    fn kw_mode(&self) -> bool { self.psr & 0x10 != 0 }

    fn command(&mut self, b: u8) {
        if self.deep_sleep { return; }                // the interface sleeps until a hardware reset
        self.cmd = b; self.args.clear(); self.out.clear(); self.out_pos = 0; self.pos = 0;
        match b {
            0x02 => { self.power = false; self.busy_until = self.now + self.variant.pof_ms * NS_PER_MS; }
            0x04 => { self.power = true; self.busy_until = self.now + self.variant.pon_ms * NS_PER_MS; }
            0x12 if !self.variant.drf_param => self.start_refresh(),
            0x40 => self.out = vec![self.temperature],
            0x70 => self.out = self.variant.rev.to_vec(),
            0x91 => self.partial = true,
            0x92 => self.partial = false,
            0xa5 => { self.forced_temp = Some(self.pending_temp); self.busy_until = self.now + 2 * NS_PER_MS; }
            _ => {}
        }
    }
    fn parameter(&mut self, b: u8) {
        if self.deep_sleep { return; }
        if matches!(self.cmd, 0x10 | 0x13) { return self.ram_byte(b); }
        self.args.push(b);
        let n = self.args.len();
        let a = &self.args;
        let hb = self.variant.h_bytes;
        match (self.cmd, n) {
            (0x00, 1) => {
                self.psr = b;
                if b & 0x01 == 0 { let psr = b; self.reset_registers(); self.psr = psr | 0x01; }
            }
            (0x07, 1) if b == 0xa5 => self.deep_sleep = true,
            // SSD2677: the refresh command carries a parameter (ssd2677.c ssd2677_power_refresh)
            (0x12, 1) if self.variant.drf_param => self.start_refresh(),
            (0x20, _) => self.lut_vcom.push(b),
            (0x50, 1) => self.cdi = b,
            (0x90, _) if n == 2 * hb + 5 => {
                let h = |i: usize| if hb == 1 { a[i] as usize } else { (a[i] as usize) << 8 | a[i + 1] as usize };
                let v = |i: usize| ((a[i] as usize & 0x01) << 8 | a[i + 1] as usize).min(self.spec.mem_height - 1);
                let (hs, he) = (h(0) & !7, h(hb) | 7);
                let (vs, ve) = (v(2 * hb), v(2 * hb + 2));
                self.window = self.window_of(hs, he, vs, ve);
            }
            (0xe6, 1) => self.pending_temp = b,
            // SSD2683: X start, X end, Y start, Y end (10 bits, high byte first), then 01h (zectrix_epd.cc SetPartialWindow)
            (0x83, 9) if self.variant.window_83 => {
                let v = |i: usize| (a[i] as usize & 0x03) << 8 | a[i + 1] as usize;
                let (hs, he, vs, ve) = (v(0) & !7, v(2) | 7, v(4).min(self.spec.mem_height - 1), v(6).min(self.spec.mem_height - 1));
                self.window = self.window_of(hs, he, vs, ve);
                self.partial = b & 0x01 != 0;
            }
            _ => {}
        }
    }
    /// The rows and byte columns of a partial window from its first and last pixel column and
    /// row. A window given end before start covers the same pixels as the other way round
    /// (**guess**: the UC8151/UC8179 datasheets only say the end shall not be below the start;
    /// rows were already taken that way), so a firmware's swapped window cannot make an empty
    /// or negative width.
    fn window_of(&self, hs: usize, he: usize, vs: usize, ve: usize) -> (usize, usize, usize, usize) {
        let bpp = self.variant.bpp;
        let last = self.bytes_per_row() - 1;
        let (c0, c1) = ((hs * bpp / 8).min(last), ((he + 1) * bpp / 8 - 1).min(last));
        (vs.min(ve), ve.max(vs), c0.min(c1), c1.max(c0))
    }
    /// The rows and byte columns the data and a refresh cover: the window inside Partial In.
    fn area(&self) -> (usize, usize, usize, usize) {
        if self.partial { self.window } else { (0, self.spec.mem_height - 1, 0, self.bytes_per_row() - 1) }
    }
    fn ram_byte(&mut self, b: u8) {
        let (r0, r1, c0, c1) = self.area();
        let w = c1 - c0 + 1;
        let (row, col) = (r0 + self.pos / w, c0 + self.pos % w);
        if row <= r1 {
            let i = row * self.bytes_per_row() + col;
            if self.cmd == 0x10 { self.dtm1[i] = b } else { self.dtm2[i] = b }
        }
        self.pos += 1;
        self.writes += 1;
    }
    /// How long the refresh takes.
    fn refresh_ms(&self) -> u64 {
        if self.variant.bpp == 2 { return if self.gray_waveform() { 1500 } else { 400 }; }
        if self.psr & 0x20 == 0 || self.lut_vcom.is_empty() { return 924; }
        let frames: u64 = self.lut_vcom.chunks(7).filter(|g| g.len() >= 6).map(|g| g[1..5].iter().map(|&t| t as u64).sum::<u64>() * g[5] as u64).sum();
        20 * frames + 85
    }
    fn gray_waveform(&self) -> bool { self.variant.grey_by_temp && self.forced_temp.is_some_and(|t| t & 0x80 != 0) }
    fn start_refresh(&mut self) {
        let (r0, r1, c0, c1) = self.area();
        let end = self.now + self.refresh_ms() * NS_PER_MS;
        self.refresh = Some(Refresh { end, rows: (r0, r1), cols: (c0, c1) });
        self.busy_until = end;
        self.version += 1;
    }
    /// The grey level of RAM pixel (`col`, `row`) as the refresh drives it.
    fn level(&self, col: usize, row: usize) -> u8 {
        let polarity = self.cdi & 0x10 != 0;
        let i = row * self.bytes_per_row();
        if self.variant.bpp == 1 {
            let ram = if self.kw_mode() { &self.dtm2 } else { &self.dtm1 };
            let white = (ram[i + col / 8] & (0x80 >> (col % 8)) != 0) == polarity;
            return if white { 255 } else { 0 };
        }
        let code = (self.dtm1[i + col / 4] >> (6 - 2 * (col % 4))) & 0x03;
        let code = if polarity { code } else { !code & 0x03 };
        if self.gray_waveform() { [0, 170, 85, 255][code as usize] } else if code & 1 != 0 { 255 } else { 0 }
    }
    fn finish_refresh(&mut self, r: Refresh) {
        let ppb = 8 / self.variant.bpp;
        let w = self.spec.mem_width;
        for row in r.rows.0..=r.rows.1 {
            for col in r.cols.0 * ppb..((r.cols.1 + 1) * ppb).min(w) {
                self.shown[row * w + col] = self.level(col, row);
            }
        }
        self.refreshes += 1;
        self.version += 1;
    }
}

impl Display for Epaper {
    fn spec(&self) -> &PanelSpec { &self.spec }
    fn frame(&self) -> Vec<u16> {
        let sp = &self.spec;
        // UD clear scans the gates from the last one, SHL clear the sources
        let (ud, shl) = (self.psr & 0x08 != 0, self.psr & 0x04 != 0);
        let mut out = Vec::with_capacity(sp.width * sp.height);
        for y in 0..sp.height {
            for x in 0..sp.width {
                let row = if ud { y + sp.y_offset } else { sp.mem_height - 1 - (y + sp.y_offset) };
                let col = if shl { x + sp.x_offset } else { sp.mem_width - 1 - (x + sp.x_offset) };
                let g = self.shown[row * sp.mem_width + col];
                out.push(super::rgb565(g, g, g));
            }
        }
        out
    }
    fn version(&self) -> u64 { self.version }
    fn status(&self) -> DisplayStatus { DisplayStatus { on: self.power, sleeping: self.deep_sleep, frames: self.refreshes, pixels_written: self.writes * 8 / self.variant.bpp as u64, resets: self.resets } }
    fn gram(&self) -> (Vec<u16>, usize, usize) {
        let (w, h) = (self.spec.mem_width, self.spec.mem_height);
        let px = (0..h).flat_map(|r| (0..w).map(move |c| (r, c))).map(|(r, c)| { let g = self.level(c, r); super::rgb565(g, g, g) }).collect();
        (px, w, h)
    }
    fn report(&self) -> String {
        format!("{} refreshes, {} RAM bytes written, {} resets; power {}, deep sleep {}, busy {}", self.refreshes, self.writes, self.resets, self.power, self.deep_sleep, self.busy_now())
    }
    /// The RESET pin: registers and the deep sleep go, the RAMs and the picture stay.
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
        if self.reading() && self.dc {
            // a bit-banged read: the chip shifts its answer out while the master clocks
            self.out_pos += 1;
            if self.out_pos >= self.out.len() * 8 { self.out.clear(); self.out_pos = 0; }
            return Some(self.out_level());
        }
        self.shift = (self.shift << 1) | mosi as u8; self.nbits += 1;
        if self.nbits == 8 { let b = self.shift; self.nbits = 0; self.shift = 0; if self.dc { self.parameter(b) } else { self.command(b) } }
        if self.reading() { Some(self.out_level()) } else { None }
    }
    fn read_bits(&mut self, bits: usize) -> Vec<u8> {
        let mut v = vec![0u8; bits.div_ceil(8)];
        for i in 0..bits {
            if self.out_level() { v[i / 8] |= 0x80 >> (i % 8); }
            if self.reading() { self.out_pos += 1; }
        }
        if self.out_pos >= self.out.len() * 8 { self.out.clear(); self.out_pos = 0; }
        v
    }
    fn reading(&self) -> bool { !self.out.is_empty() }
    fn out_level(&self) -> bool { self.out_pos < self.out.len() * 8 && self.out[self.out_pos / 8] & (0x80 >> (self.out_pos % 8)) != 0 }
    /// BUSY_N: low while the controller works.
    fn busy(&self) -> Option<bool> { Some(!self.busy_now()) }
    fn next_change(&self) -> Option<u64> { self.refresh.as_ref().map(|r| r.end).into_iter().chain((self.now < self.busy_until).then_some(self.busy_until)).min() }
    fn advance(&mut self, now_ns: u64) {
        self.now = self.now.max(now_ns);
        if self.refresh.as_ref().is_some_and(|r| self.now >= r.end) {
            let r = self.refresh.take().unwrap();
            self.finish_refresh(r);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::display::test_util::cmd;

    const MS: u64 = NS_PER_MS;
    fn wait_busy(e: &mut Epaper) -> u64 {
        let start = e.now;
        while e.busy() == Some(false) { let t = e.now + MS; e.advance(t); assert!(e.now - start < 10_000 * MS, "BUSY_N never rose"); }
        e.now - start
    }
    /// M5GFX Panel_GDEW0154M09::getInitCommands, without the LUT bodies but for 20h.
    fn m5gfx_init(e: &mut Epaper) {
        cmd(e, 0x00, &[0xdf, 0x0e]);
        cmd(e, 0x4d, &[0x55]);
        cmd(e, 0x61, &[0xc8, 0x00, 0xc8]);
        cmd(e, 0x04, &[]);
        assert!((150 * MS..300 * MS).contains(&wait_busy(e)), "power on");
        cmd(e, 0x00, &[0xff, 0x0e]);
        let mut lut = vec![0u8; 56];
        lut[..7].copy_from_slice(&[0x01, 0x04, 0x04, 0x03, 0x01, 0x01, 0x01]);
        lut[12] = 0x01;
        cmd(e, 0x20, &lut);
    }

    #[test]
    fn the_revision_read_is_what_m5gfx_detects() {
        let mut e = Epaper::new(GDEW0154M09);
        cmd(&mut e, 0x70, &[]);
        assert!(e.reading());
        let id = e.read_bits(32);
        // M5GFX _read_panel_id: the first byte in the low byte
        let id = u32::from_le_bytes([id[0], id[1], id[2], id[3]]);
        assert_eq!(id & 0xffff_00ff, 0x00f0_0000);
        assert!(!e.reading());
        cmd(&mut e, 0x2f, &[]);
        assert_eq!(e.read_bits(32), vec![0; 4], "not the GDEW0154D67's answer");
    }

    #[test]
    fn m5gfx_partial_window_draw_and_refresh() {
        let mut e = Epaper::new(GDEW0154M09);
        m5gfx_init(&mut e);
        cmd(&mut e, 0x50, &[0xd7]);
        // _exec_transfer(0x13, x 8..15, y 10..11): 91h 90h, xs, xe, VRST, VRED, PT_SCAN
        cmd(&mut e, 0x91, &[]);
        cmd(&mut e, 0x90, &[8, 8, 0, 10, 0, 11, 1]);
        cmd(&mut e, 0x13, &[0x0f, 0xf0]);
        assert_eq!((e.dtm2[10 * 25 + 1], e.dtm2[11 * 25 + 1]), (0x0f, 0xf0));
        cmd(&mut e, 0x12, &[]);
        let t = wait_busy(&mut e);
        assert!((300 * MS..350 * MS).contains(&t), "the register waveform's refresh takes {t} ns");
        let f = e.frame();
        assert_eq!((f[10 * 200 + 8], f[10 * 200 + 12], f[11 * 200 + 8], f[11 * 200 + 12]), (0, 0xffff, 0xffff, 0));
        assert_eq!(f[0], 0xffff);
        // with DDX[0] clear (M5GFX invert) a 1 is black
        cmd(&mut e, 0x50, &[0xc7]);
        cmd(&mut e, 0x12, &[]);
        wait_busy(&mut e);
        assert_eq!(e.frame()[10 * 200 + 12], 0);
        assert_eq!(e.frame()[0], 0xffff, "outside the window nothing changed");
    }

    #[test]
    fn a_window_given_end_before_start_is_taken_the_other_way_round() {
        let mut e = Epaper::new(GDEW0154M09);
        m5gfx_init(&mut e);
        cmd(&mut e, 0x91, &[]);
        // HRST 16 > HRED 8, VRST 11 > VRED 10: once a width underflow
        cmd(&mut e, 0x90, &[16, 8, 0, 11, 0, 10, 1]);
        cmd(&mut e, 0x13, &[0x0f, 0xf0, 0x55, 0xaa, 0x01]);
        assert_eq!((e.dtm2[10 * 25 + 1], e.dtm2[10 * 25 + 2], e.dtm2[11 * 25 + 1], e.dtm2[11 * 25 + 2]), (0x0f, 0xf0, 0x55, 0xaa));
        assert_eq!(e.dtm2[12 * 25 + 1], 0xff, "the byte past the window's end goes nowhere");
    }

    #[test]
    fn ink_espi_full_refresh_with_the_otp_waveform() {
        // the M5Core-Ink library before M5GFX (Ink_eSPI.cpp 2022): init list, 10h old, 13h new, 12h
        let mut e = Epaper::new(GDEW0154M09);
        cmd(&mut e, 0x00, &[0xdf, 0x0e]);
        cmd(&mut e, 0x50, &[0xd7]);
        cmd(&mut e, 0x04, &[]);
        wait_busy(&mut e);
        cmd(&mut e, 0x10, &vec![0xff; 5000]);
        let mut new = vec![0xff; 5000];
        new[4999] = 0xfe;
        cmd(&mut e, 0x13, &new);
        cmd(&mut e, 0x12, &[]);
        assert_eq!(e.busy(), Some(false));
        assert!((900 * MS..950 * MS).contains(&wait_busy(&mut e)));
        assert_eq!(e.frame()[200 * 200 - 1], 0);
        // deep sleep until the reset pin; the picture stays
        cmd(&mut e, 0x07, &[0xa5]);
        cmd(&mut e, 0x50, &[0xc7]);
        assert_eq!(e.cdi, 0xd7, "commands are ignored in deep sleep");
        e.reset();
        assert_eq!(e.frame()[200 * 200 - 1], 0);
    }

    #[test]
    fn ssd2677_mono_and_four_level_frames() {
        let mut e = Epaper::new(SSD2677_800X480);
        cmd(&mut e, 0x70, &[]);
        assert_eq!(e.read_bits(8), vec![0x07]);
        // ssd2677_init_otp then a full refresh: E0h, E6h at a temperature below 0, A5h, 10h, 04h, 12h 00h
        cmd(&mut e, 0x00, &[0x2f, 0x0e]);
        cmd(&mut e, 0x50, &[0x77]);
        cmd(&mut e, 0x61, &[0x03, 0x20, 0x02, 0xa8]);
        cmd(&mut e, 0x40, &[]);
        assert_eq!(e.read_bits(8), vec![25]);
        cmd(&mut e, 0xe0, &[0x12]);
        cmd(&mut e, 0xe6, &[0xee]);
        cmd(&mut e, 0xa5, &[]);
        wait_busy(&mut e);
        let mut frame = vec![0xffu8; 200 * 480];
        frame[0] = 0b00_10_01_11;                        // black, dark, light, white
        cmd(&mut e, 0x10, &frame);
        cmd(&mut e, 0x04, &[]);
        wait_busy(&mut e);
        cmd(&mut e, 0x12, &[0x00]);
        assert!(wait_busy(&mut e) >= 1500 * MS);
        let f = e.frame();
        assert_eq!(&f[..4], &[0, super::super::rgb565(85, 85, 85), super::super::rgb565(170, 170, 170), 0xffff]);
        // a partial refresh at a real temperature: the low bit is the new pixel
        cmd(&mut e, 0xe6, &[0x19]);
        cmd(&mut e, 0xa5, &[]);
        frame[0] = 0b01_10_00_11;
        cmd(&mut e, 0x10, &frame);
        cmd(&mut e, 0x12, &[0x00]);
        wait_busy(&mut e);
        assert_eq!(&e.frame()[..4], &[0xffff, 0, 0, 0xffff]);
    }

    /// zectrix_epd.cc: SelectOtp, SetTemperatureForOtp (40h read back), a full frame of 2-bit
    /// codes (00b black, 01b white) and TriggerOtpRefresh; then a partial window through 83h with
    /// old/new codes, the refresh changing only it.
    #[test]
    fn ssd2683_full_and_partial_frames() {
        let mut e = Epaper::new(SSD2683_400X300);
        cmd(&mut e, 0x00, &[0x2f, 0x0e]);
        cmd(&mut e, 0xe9, &[0x01]);
        cmd(&mut e, 0x40, &[]);
        assert_eq!(e.read_bits(8), vec![25]);
        cmd(&mut e, 0xe0, &[0x02]);
        cmd(&mut e, 0xe6, &[241]);
        cmd(&mut e, 0xa5, &[]);
        wait_busy(&mut e);
        // the left half black, the right half white (a row is 100 bytes)
        let row: Vec<u8> = (0..100).map(|i| if i < 50 { 0x00 } else { 0x55 }).collect();
        let frame: Vec<u8> = (0..300).flat_map(|_| row.clone()).collect();
        cmd(&mut e, 0x10, &frame);
        cmd(&mut e, 0x04, &[]); wait_busy(&mut e);
        cmd(&mut e, 0x12, &[0x00]); wait_busy(&mut e);
        cmd(&mut e, 0x02, &[0x00]); wait_busy(&mut e);
        let f = e.frame();
        assert_eq!((f[0], f[399], f[299 * 400 + 399]), (0, 0xffff, 0xffff));
        // a partial window x 8..15, y 10..11: old white, new black where it was white
        e.reset();
        cmd(&mut e, 0x00, &[0x2f, 0x0e]);
        cmd(&mut e, 0x83, &[0x00, 0x08, 0x00, 0x0f, 0x00, 0x0a, 0x00, 0x0b, 0x01]);
        cmd(&mut e, 0x10, &[0x00; 4]);
        cmd(&mut e, 0x04, &[]); wait_busy(&mut e);
        cmd(&mut e, 0x12, &[0x00]); wait_busy(&mut e);
        let f = e.frame();
        assert_eq!((f[10 * 400 + 8], f[10 * 400 + 15], f[12 * 400 + 8]), (0, 0, 0));
        // the data went into the window: the right half outside it is untouched
        assert_eq!((f[10 * 400 + 300], f[11 * 400 + 16]), (0xffff, 0));
        let mut e2 = Epaper::new(SSD2683_400X300);
        cmd(&mut e2, 0x83, &[0x00, 0x00, 0x01, 0x8f, 0x00, 0x00, 0x00, 0x00, 0x01]);
        cmd(&mut e2, 0x10, &[0x55; 100]);
        cmd(&mut e2, 0x12, &[0x00]); wait_busy(&mut e2);
        assert_eq!(e2.frame()[200], 0xffff);
    }
}
