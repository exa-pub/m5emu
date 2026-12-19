//! A HUB75 LED matrix: panels of RGB LEDs behind shift-register column drivers and a row decoder,
//! chained so that the data of one panel's last driver goes on into the next. What the lines do,
//! as the drivers' bit streams use them (esp-hub75 v0.3.6 `gdma_dma.cpp`: the word layout, a
//! row's data shifted while the row before it shows, LAT on its last word, OE low in a window
//! between, BCM by repeating bit planes,
//! <https://github.com/esphome-libs/esp-hub75/blob/a087930a2d1d4b45f43dd8a0118a8804432ed11c/components/hub75/src/platforms/gdma/gdma_dma.cpp>;
//! ESP32-HUB75-MatrixPanel-DMA's README, "Latch Blanking": OE off around LAT,
//! <https://github.com/mrcodetastic/ESP32-HUB75-MatrixPanel-DMA/blob/b0249c8764edee5e6bfe61761ca16f886bd8364a/README.md>):
//!
//! - R1 G1 B1 carry a column of the upper half, R2 G2 B2 of the lower half; a rising edge of
//!   CLK shifts them in, the column nearest the input moving on towards the far end of the chain,
//!   so after a row's worth of clocks the first column sent is at the far end (the left column of
//!   the last panel, the drivers' x = 0);
//! - LAT copies the shift registers into the output latches (the latch holds when LAT falls);
//! - A..E select a row of each half (row `a` and row `a + height / 2`): the row decoder drives it
//!   while OE is low (OE is active low), and the latched columns light;
//! - the drivers show a colour by binary-coded modulation, bit planes latched in turn and lit
//!   for times in proportion to their weights, the rows one after another.
//!
//! The model integrates what the glass emits: for every clock of the stream with OE low, each lit
//! LED of the addressed rows collects one clock of light. It looks at the stream from one wrap of
//! the row address (the address falling) to the next, a whole refresh in which every row had its
//! turn, and shows the light of each LED against all the light its row could have had (the
//! refresh's clocks over the rows of a half) as sRGB, so a picture the driver sends at full
//! brightness through its gamma table comes back as the colours it was drawn with. Between such
//! looks it skips the stream (`wants_stream`), one look every `LOOK_INTERVAL_NS`.
//!
//! Shift drivers: a generic one (ICN2037 and the like) latches whenever LAT pulses; the FM6126A
//! (and ICN2038S) takes LAT held high over 11 clocks as a write of its first configuration register
//! and over 12 as one of its second, which drivers send at start-up (esp-hub75 v0.3.6
//! `drivers/fm6126a.cpp`, after ESP32-HUB75-MatrixPanel-DMA's `leddrivers.cpp`; the bits are
//! described only by measurements, Waveshare's `FM6126A.md`). The model keeps what was written.
//! Guesses: the registers do not change the picture (REG1 sets the current, REG2 bit 9 the
//! output, by those measurements; a panel that never got them shows what it is sent); LAT held
//! for other counts latches the data.
use super::{Controller, Display, DisplayStatus, Interface, PanelSpec};

/// The panel's lines as bits of the words it is given (`Hub75Panel::stream`, `lines`).
pub mod line {
    pub const R1: u16 = 1 << 0;
    pub const G1: u16 = 1 << 1;
    pub const B1: u16 = 1 << 2;
    pub const R2: u16 = 1 << 3;
    pub const G2: u16 = 1 << 4;
    pub const B2: u16 = 1 << 5;
    /// A..E: bits 6..10, the row address
    pub const ADDR_SHIFT: u16 = 6;
    pub const LAT: u16 = 1 << 11;
    /// output enable, active low
    pub const OE: u16 = 1 << 12;
    pub const CLK: u16 = 1 << 13;
    /// how many lines there are, in this order: R1 G1 B1 R2 G2 B2 A B C D E LAT OE CLK
    pub const COUNT: usize = 14;
}

/// How long the panel goes without looking at the stream after a look, ns (25 looks a second).
pub const LOOK_INTERVAL_NS: u64 = 40_000_000;
/// A look gives up after so many clocks without the address wrapping (a stream that does not
/// scan): the light of what it saw is shown as if that were a refresh.
const LOOK_MAX_CLOCKS: u64 = 1 << 24;

/// The chip on the panel's columns.
#[derive(Clone, Copy, Debug, PartialEq, Eq, emu_snap::Snap)]
pub enum ShiftDriver {
    /// plain shift registers with a latch (ICN2037, FM6124 without its registers, …)
    Generic,
    /// FM6126A / ICN2038S: LAT held over 11 or 12 clocks writes a configuration register
    Fm6126a,
}

/// A spec for one generic panel of `width` × `height` LEDs (`display::build`).
pub const fn spec(name: &'static str, width: usize, height: usize) -> PanelSpec {
    let mut s = PanelSpec::dcs(name, width, height, [0; 3]);
    s.controller = Controller::Hub75;
    s.interface = Interface::Hub75;
    s.awake_at_reset = true;
    s
}

#[derive(emu_snap::Snap)]
pub struct Hub75Panel {
    spec: PanelSpec,
    driver: ShiftDriver,
    /// one panel's LEDs
    panel_w: usize,
    panel_h: usize,
    /// where each panel of the chain sits on the glass, the one at the input first: its top left LED
    places: Vec<(usize, usize)>,
    /// the chain's shift registers, the six colour lines of a column in a byte, as a ring whose
    /// next write goes to `head` (the oldest column, at the far end, is at `head` too)
    shift: Vec<u8>,
    head: usize,
    /// the output latches, the far end of the chain first
    latch: Vec<u8>,
    /// the glass pixel of each chain column for row 0 of its panel
    column_pixel: Vec<usize>,
    /// the lines as last seen
    levels: u16,
    /// clocks with LAT high so far
    lat_clocks: u32,
    /// FM6126A configuration registers as written, of the driver nearest the input
    pub regs: [u16; 2],
    pub reg_writes: u64,
    /// the light each LED collected in this look, R G B per glass pixel, in clocks
    light: Vec<u32>,
    /// clocks of the current run of address and OE, not yet added to `light`
    run: u64,
    /// a look is under way, and its first wrap of the address was seen; its clocks since then
    looking: bool,
    window: bool,
    window_clocks: u64,
    look_clocks: u64,
    next_look_ns: u64,
    now_ns: u64,
    frame: Vec<u16>,
    version: u64,
    frames: u64,
    clocks: u64,
}

impl Hub75Panel {
    /// A chain of panels of `panel_w` × `panel_h` LEDs with `driver` on their columns, placed on a
    /// glass of `glass_w` × `glass_h` at `places` (the panel at the input first), all upright.
    pub fn new(name: &'static str, driver: ShiftDriver, panel_w: usize, panel_h: usize, places: &[(usize, usize)], glass_w: usize, glass_h: usize) -> Self {
        let n = places.len().max(1);
        let len = panel_w * n;
        let mut column_pixel = vec![0; len];
        for (p, &(px, py)) in places.iter().enumerate() {
            // panel p holds the columns sent p panels before the last ones: the far panel the first
            let first = (n - 1 - p) * panel_w;
            for x in 0..panel_w { column_pixel[first + x] = py * glass_w + px + x; }
        }
        Hub75Panel {
            spec: spec(name, glass_w, glass_h), driver, panel_w, panel_h, places: places.to_vec(),
            shift: vec![0; len], head: 0, latch: vec![0; len], column_pixel, levels: line::OE, lat_clocks: 0,
            regs: [0; 2], reg_writes: 0, light: vec![0; glass_w * glass_h * 3], run: 0,
            looking: false, window: false, window_clocks: 0, look_clocks: 0, next_look_ns: 0, now_ns: 0,
            frame: vec![0; glass_w * glass_h], version: 0, frames: 0, clocks: 0,
        }
    }

    /// One panel of `width` × `height` LEDs.
    pub fn single(name: &'static str, driver: ShiftDriver, width: usize, height: usize) -> Self {
        Self::new(name, driver, width, height, &[(0, 0)], width, height)
    }

    /// Rows of each half: what the address selects.
    fn scan(&self) -> usize { self.panel_h / 2 }

    /// The panel wants to see the stream at `now_ns`: a look is under way or due.
    pub fn wants_stream(&self, now_ns: u64) -> bool { self.looking || now_ns >= self.next_look_ns }

    /// Words of a running stream, one per CLK period, the lines as `line` numbers them (CLK is
    /// the stream's own clock, its bit is ignored): LAT, OE and the address take their levels at
    /// the start of a period, the colour lines are shifted in at its rising edge.
    pub fn stream(&mut self, now_ns: u64, words: &[u16]) {
        self.now_ns = now_ns;
        self.clocks += words.len() as u64;
        if !self.looking {
            if now_ns < self.next_look_ns { return; }
            self.looking = true; self.window = false; self.look_clocks = 0;
        }
        for &w in words {
            self.control(w);
            self.shift_in(w);
            self.run += 1;
            self.window_clocks += 1;
            self.look_clocks += 1;
            if self.look_clocks >= LOOK_MAX_CLOCKS { self.flush(); self.wrapped(); self.look_clocks = 0; }
        }
    }

    /// The lines changed level (pins the firmware toggles itself): CLK's rising edge shifts.
    pub fn lines(&mut self, v: u16) {
        let rising = v & line::CLK != 0 && self.levels & line::CLK == 0;
        if (v ^ self.levels) & !(line::CLK) != 0 { self.control(v); }
        if rising { self.shift_in(v); }
        self.levels = v;
    }

    /// LAT, OE and the address take `v`'s levels.
    fn control(&mut self, v: u16) {
        let old = self.levels;
        let addr_mask = 0x1f << line::ADDR_SHIFT;
        if (v ^ old) & (addr_mask | line::OE) != 0 {
            self.flush();
            let (a_old, a_new) = ((old & addr_mask) >> line::ADDR_SHIFT, (v & addr_mask) >> line::ADDR_SHIFT);
            if a_new < a_old && self.looking { self.wrapped(); }
        }
        if old & line::LAT != 0 && v & line::LAT == 0 { self.lat_fell(); }
        self.levels = (v & !line::CLK) | (self.levels & line::CLK);
    }

    fn shift_in(&mut self, v: u16) {
        if self.levels & line::LAT != 0 || v & line::LAT != 0 { self.lat_clocks += 1; }
        self.shift[self.head] = (v & 0x3f) as u8;
        self.head = (self.head + 1) % self.shift.len();
    }

    /// LAT fell after `lat_clocks` clocks high: a data latch, or an FM6126A register write.
    fn lat_fell(&mut self) {
        let n = std::mem::take(&mut self.lat_clocks);
        if self.driver == ShiftDriver::Fm6126a && (n == 11 || n == 12) {
            // the 16 bits of the driver nearest the input, on R1, the first shifted the highest
            let len = self.shift.len();
            let mut v = 0u16;
            for k in 0..16.min(len) { v = v << 1 | (self.shift[(self.head + len - 16.min(len) + k) % len] & 1) as u16; }
            self.regs[(n - 11) as usize] = v;
            self.reg_writes += 1;
            return;
        }
        self.flush();
        let len = self.shift.len();
        for k in 0..len { self.latch[k] = self.shift[(self.head + k) % len]; }
    }

    /// Add the light of the run of clocks just ended (address and OE unchanged) to the look.
    fn flush(&mut self) {
        let run = std::mem::take(&mut self.run);
        if run == 0 || !self.window || self.levels & line::OE != 0 { return; }
        let a = ((self.levels >> line::ADDR_SHIFT) & 0x1f) as usize;
        let scan = self.scan();
        if a >= scan { return; }
        let gw = self.spec.width;
        let run = run as u32;
        for (k, &bits) in self.latch.iter().enumerate() {
            if bits == 0 { continue; }
            let top = (self.column_pixel[k] + a * gw) * 3;
            let bottom = top + scan * gw * 3;
            for c in 0..3 {
                if bits & (1 << c) != 0 { self.light[top + c] = self.light[top + c].saturating_add(run); }
                if bits & (8 << c) != 0 { self.light[bottom + c] = self.light[bottom + c].saturating_add(run); }
            }
        }
    }

    /// The address wrapped: a refresh begins; the look's first one starts its window, the next
    /// one ends it.
    fn wrapped(&mut self) {
        if self.window { self.publish_now(); return; }
        self.window = true;
        self.window_clocks = 0;
        self.light.iter_mut().for_each(|l| *l = 0);
    }

    /// Show the look: each LED's light against what its row could have had, as sRGB.
    fn publish_now(&mut self) {
        let full = (self.window_clocks as f64 / self.scan().max(1) as f64).max(1.0);
        let mut lut = [0u8; 256];
        for (i, v) in lut.iter_mut().enumerate() { *v = (255.0 * (i as f64 / 255.0).powf(1.0 / 2.2) + 0.5) as u8; }
        for (px, rgb) in self.frame.iter_mut().zip(self.light.chunks_exact(3)) {
            let level = |l: u32| lut[((l as f64 / full).min(1.0) * 255.0 + 0.5) as usize] as u16;
            let (r, g, b) = (level(rgb[0]), level(rgb[1]), level(rgb[2]));
            *px = (r >> 3) << 11 | (g >> 2) << 5 | b >> 3;
        }
        self.version += 1;
        self.frames += 1;
        self.looking = false;
        self.window = false;
        self.next_look_ns = self.now_ns + LOOK_INTERVAL_NS;
    }
}

impl Display for Hub75Panel {
    fn spec(&self) -> &PanelSpec { &self.spec }
    fn frame(&self) -> Vec<u16> { self.frame.clone() }
    fn version(&self) -> u64 { self.version }
    fn status(&self) -> DisplayStatus { DisplayStatus { on: self.frames > 0, sleeping: false, frames: self.frames, pixels_written: self.clocks, resets: 0 } }
    /// The output latches as a picture: the last row latched, on every row.
    fn gram(&self) -> (Vec<u16>, usize, usize) {
        let colour = |b: u8| (if b & 1 != 0 { 0xf800 } else { 0 }) | (if b & 2 != 0 { 0x07e0 } else { 0 }) | (if b & 4 != 0 { 0x001f } else { 0 });
        (self.latch.iter().map(|&b| colour(b)).collect(), self.latch.len(), 1)
    }
    fn report(&self) -> String {
        let regs = if self.driver == ShiftDriver::Fm6126a { format!(", REG1 {:04x} REG2 {:04x} ({} writes)", self.regs[0], self.regs[1], self.reg_writes) } else { String::new() };
        format!("{}: {} looks, {} clocks{regs}", self.spec.name, self.frames, self.clocks)
    }
    /// No supply: the LEDs go dark, the registers and latches lose what they held.
    fn reset(&mut self) {
        let (name, driver, (w, h), places, (gw, gh)) = (self.spec.name, self.driver, (self.panel_w, self.panel_h), self.places.clone(), (self.spec.width, self.spec.height));
        *self = Hub75Panel::new(name, driver, w, h, &places, gw, gh);
    }
    fn set_dc(&mut self, _level: bool) {}
    fn dc(&self) -> bool { false }
    fn deselect(&mut self) {}
    fn write_bits(&mut self, _data: &[u8], _bits: usize) {}
    fn clock(&mut self, _mosi: bool) -> Option<bool> { None }
    fn read_bits(&mut self, bits: usize) -> Vec<u8> { vec![0xff; bits.div_ceil(8)] }
}

#[cfg(test)]
mod tests {
    use super::*;
    use line::*;

    /// esp-hub75's buffers for one bit plane of a row: the address, OE low in the middle (the
    /// brightness window), LAT on the last word (`initialize_buffer_internal`,
    /// `set_brightness_oe_internal`).
    fn plane(width: usize, addr: u16, colours: &[u16], oe_from: usize, oe_to: usize) -> Vec<u16> {
        (0..width).map(|x| {
            let mut w = addr << ADDR_SHIFT | colours[x % colours.len()];
            if !(oe_from..oe_to).contains(&x) { w |= OE; }
            if x == width - 1 { w |= LAT; }
            w
        }).collect()
    }

    /// Two refreshes of a 64 × 32 panel where every row latches `colours` and shows them with
    /// OE low for `on` of 64 clocks.
    fn refreshes(p: &mut Hub75Panel, colours: &[u16], on: usize) {
        for _ in 0..3 {
            for row in 0..16u16 {
                // a row's data goes out while the previous row is shown: the address of the plane
                // is that of the data latched at its end
                let words = plane(64, row, colours, 1, 1 + on);
                p.stream(0, &words);
            }
        }
    }

    #[test]
    fn a_full_white_refresh_shows_white_and_half_the_time_shows_less() {
        let mut p = Hub75Panel::single("test", ShiftDriver::Generic, 64, 32);
        assert!(p.wants_stream(0));
        refreshes(&mut p, &[R1 | G1 | B1 | R2 | G2 | B2], 63);
        assert_eq!(p.status().frames, 1);
        let f = p.frame();
        // each row is lit 63 of every 64 clocks it is addressed
        assert!(f.iter().all(|&px| px == 0xffff), "{:04x?}", &f[..4]);
        assert!(!p.wants_stream(1), "the next look waits");
        let mut q = Hub75Panel::single("test", ShiftDriver::Generic, 64, 32);
        refreshes(&mut q, &[R1 | R2], 16);
        let red = (q.frame()[0] >> 11) as u32 * 255 / 31;
        // a quarter of the light: (1/4)^(1/2.2) of full scale
        assert!((130..=145).contains(&red), "{red}");
        assert_eq!(q.frame()[0] & 0x07ff, 0, "green and blue stay dark");
    }

    #[test]
    fn the_first_column_sent_lands_at_the_far_end_and_halves_take_their_lines() {
        let mut p = Hub75Panel::single("test", ShiftDriver::Generic, 64, 32);
        let mut colours = vec![0u16; 64];
        colours[0] = R1;          // x = 0, upper half: red
        colours[63] = B2;         // x = 63, lower half: blue
        refreshes(&mut p, &colours, 63);
        let f = p.frame();
        assert_eq!(f[0] & 0xf800, 0xf800, "top left red");
        assert_eq!(f[16 * 64 + 63] & 0x001f, 0x001f, "lower half's right column blue");
        assert_eq!(f[1], 0);
    }

    #[test]
    fn chained_panels_take_the_columns_sent_first_at_the_far_one() {
        // two 64 × 32 panels stacked: the one at the input on top
        let mut p = Hub75Panel::new("test", ShiftDriver::Generic, 64, 32, &[(0, 0), (0, 32)], 64, 64);
        for _ in 0..3 {
            for row in 0..16u16 {
                let mut words: Vec<u16> = (0..128).map(|x| row << ADDR_SHIFT | if x < 64 { G1 } else { R1 }).collect();
                words[127] |= LAT;
                p.stream(0, &words);
            }
        }
        let f = p.frame();
        assert_eq!(f[0] & 0xf800, 0xf800, "the input panel shows the columns sent last");
        assert_eq!(f[32 * 64] & 0x07e0, 0x07e0, "the far panel those sent first");
    }

    #[test]
    fn fm6126a_takes_long_latches_as_register_writes() {
        // esp-hub75 `fm6126a_init`: LAT high over the last 11 clocks writes REG1, 12 REG2
        let reg1 = [0u16, 0, 0, 0, 0, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0];
        let mut p = Hub75Panel::single("test", ShiftDriver::Fm6126a, 64, 32);
        let level = |p: &mut Hub75Panel, v: u16| p.lines(v);
        for i in 0..64 {
            let data = if reg1[i % 16] != 0 { R1 | G1 | B1 | R2 | G2 | B2 } else { 0 };
            let lat = if i > 64 - 12 { LAT } else { 0 };
            level(&mut p, OE | lat | data);
            level(&mut p, OE | lat | data | CLK);
        }
        level(&mut p, OE);
        assert_eq!(p.reg_writes, 1);
        assert_eq!(p.regs[0], 0b0000_0111_1110_0000);
        assert!(p.latch.iter().all(|&b| b == 0), "no data latched");
    }
}
