//! ITE IT8951: an e-paper timing controller with its own image memory, reached over SPI (M5Stack
//! Paper: a 960 × 540 ED047TC1 glass). Its host interface, as M5EPD's `M5EPD_Driver.cpp` and
//! M5GFX's `Panel_IT8951.inl` drive it (both pinned in the README):
//!
//! - Every transfer, chip select low, begins with a 16-bit preamble: 6000h a command, 0000h data
//!   words, 1000h a read; the words follow most significant byte first. A read clocks out one
//!   dummy word, then the data. HRDY (the board's BUSY line) is high when the controller takes
//!   the next word.
//! - Commands: SYS_RUN 0001h, STANDBY 0002h, SLEEP 0003h, REG_RD 0010h (address, then a read),
//!   REG_WR 0011h (address, value), LD_IMG 0020h (mode) and LD_IMG_AREA 0021h (mode, x, y, w, h)
//!   followed by pixel words until LD_IMG_END 0022h, DPY_AREA 0034h (x, y, w, h, update mode),
//!   DPY_BUF_AREA 0037h (the same and the buffer's address, low word first), VCOM 0039h (0 reads
//!   it, 1 sets it to the next word), GET_DEV_INFO 0302h (a read of 20 words: width, height, the
//!   image buffer's address low and high, firmware and LUT version strings).
//! - The load mode word: endianness in bit 8, bits per pixel in bits 5..4 (0 = 2, 1 = 3, 2 = 4,
//!   3 = 8), rotation in bits 1..0 (counter-clockwise quarter turns: the area is in the turned
//!   picture's coordinates). Loads go to the image buffer at LISAR (registers 0208h and 020Ah),
//!   one byte per pixel, the width of the panel a row; a word covers pixels aligned to the word's
//!   size in the row and only those inside the area are written (M5GFX writeImage packs the first
//!   pixel at the nibble its x selects). Big-endian 4-bit words carry the leftmost pixel in bits
//!   15..12 (M5GFX's packing); 0 is black, 15 white.
//! - A display update runs on a LUT engine: LUTAFSR (1224h) reads non-zero while one works.
//!   Update modes (M5EPD `m5epd_update_mode_t`): 0 INIT clears to white, 1 DU and 6 DU4 / 7 A2
//!   drive black or white, the others 16 grey levels.
//!
//! HRDY is low while the controller is unpowered or held in reset — M5GFX's M5Paper detection
//! reads it low with the reset asserted and then waits up to 1024 ms for it to rise
//! (`board_detect/m5/esp32_d0wdq6.inl`, `paper_family_detector_t`).
//!
//! Guesses, listed in the README: how long the updates take (INIT 2 s, GC16 / GL16 / GLR16 /
//! GLD16 450 ms, DU 260 ms, DU4 and A2 120 ms); HRDY rises 100 ms after the reset ends and is not
//! held low while the controller runs (it takes words at once); little-endian 4-bit words carry the leftmost pixel in bits 3..0; the version strings
//! of GET_DEV_INFO are empty; the image memory is lost with the supply, the glass keeps its
//! picture; the 3-bit mode is taken as 4-bit; the memory burst commands are accepted and ignored.
use super::{Controller, Display, DisplayStatus, Interface, PanelSpec};
use std::collections::HashMap;

const NS_PER_MS: u64 = 1_000_000;
/// How long HRDY stays low after the supply comes and the reset ends (a guess).
const BOOT_NS: u64 = 100 * NS_PER_MS;

/// The M5Paper's ED047TC1 behind an IT8951: 960 × 540 (M5EPD `M5EPD_PANEL_W` / `_H`).
pub const IT8951_960X540: PanelSpec = PanelSpec { controller: Controller::It8951, interface: Interface::Spi4, ..PanelSpec::dcs("IT8951", 960, 540, [0; 3]) };
pub const SPECS: &[PanelSpec] = &[IT8951_960X540];

/// Where the image buffer is, as GET_DEV_INFO reports it (M5EPD's default `_tar_memaddr`).
pub const IMAGE_BUFFER: u32 = 0x0012_36e0;
pub const LUTAFSR: u16 = 0x1224;
pub const LISAR: u16 = 0x0208;
pub const I80CPCR: u16 = 0x0004;

#[derive(Clone, Copy, PartialEq, Eq, Debug, emu_snap::Snap)]
enum Phase { Preamble, Command, Data, Read }

/// A display update running on a LUT engine.
#[derive(emu_snap::Snap)]
struct Update { end: u64, area: (usize, usize, usize, usize), mode: u16, buffer: u32 }

#[derive(emu_snap::Snap)]
pub struct It8951 {
    pub spec: PanelSpec,
    /// image buffers by start address, one byte per pixel
    memory: HashMap<u32, Vec<u8>>,
    /// what the glass shows, a grey level (0..255) per pixel
    pub shown: Vec<u8>,
    regs: HashMap<u16, u16>,
    pub vcom: u16,
    pub running: bool,
    pub sleeping: bool,
    /// unpowered or held in reset
    held: bool,
    ready_at: u64,
    phase: Phase,
    /// the bits of the word being received
    acc: u32, nacc: u8,
    cmd: u16, args: Vec<u16>,
    /// an image load in progress: mode, x, y, w, h and the next word's position
    load: Option<Load>,
    /// what a read returns, after its dummy word
    pending: Vec<u16>,
    out: Vec<u16>, out_bit: usize,
    updates: Vec<Update>,
    now: u64,
    version: u64, pub refreshes: u64, resets: u64, words: u64,
}

#[derive(Clone, Copy, Debug, emu_snap::Snap)]
struct Load { mode: u16, x: usize, y: usize, w: usize, h: usize, buffer: u32, /// word position in the area
    col: usize, row: usize }

impl It8951 {
    pub fn new(spec: PanelSpec) -> Self {
        It8951 { spec, memory: HashMap::new(), shown: vec![0xff; spec.mem_width * spec.mem_height], regs: HashMap::new(), vcom: 0, running: true, sleeping: false, held: false, ready_at: 0,
                 phase: Phase::Preamble, acc: 0, nacc: 0, cmd: 0, args: Vec::new(), load: None, pending: Vec::new(), out: Vec::new(), out_bit: 0,
                 updates: Vec::new(), now: 0, version: 0, refreshes: 0, resets: 0, words: 0 }
    }
    pub fn busy_now(&self) -> bool { !self.updates.is_empty() }
    fn reg(&self, a: u16) -> u16 {
        match a {
            LUTAFSR => if self.updates.is_empty() { 0 } else { 1 },
            _ => self.regs.get(&a).copied().unwrap_or(0),
        }
    }
    fn lisar(&self) -> u32 { (self.reg(LISAR + 2) as u32) << 16 | self.reg(LISAR) as u32 }

    fn word(&mut self, w: u16) {
        self.words += 1;
        match self.phase {
            Phase::Preamble => self.phase = match w { 0x6000 => Phase::Command, 0x1000 => { self.out = std::iter::once(0).chain(self.pending.drain(..)).collect(); self.out_bit = 0; Phase::Read } _ => Phase::Data },
            Phase::Command => { self.command(w); self.phase = Phase::Data; }
            Phase::Data => self.data(w),
            Phase::Read => {}
        }
    }
    fn command(&mut self, c: u16) {
        self.cmd = c; self.args.clear();
        match c {
            0x0001 => { self.running = true; self.sleeping = false; }
            0x0002 => self.running = false,
            0x0003 => { self.running = false; self.sleeping = true; }
            0x0022 => self.load = None,
            0x0302 => {
                let (w, h) = (self.spec.mem_width as u16, self.spec.mem_height as u16);
                self.pending = vec![w, h, IMAGE_BUFFER as u16, (IMAGE_BUFFER >> 16) as u16];
                self.pending.resize(20, 0);
            }
            _ => {}
        }
    }
    fn data(&mut self, w: u16) {
        if let Some(load) = self.load { return self.pixels(load, w); }
        self.args.push(w);
        let a = self.args.clone();
        match (self.cmd, a.len()) {
            (0x0010, 1) => self.pending = vec![self.reg(a[0])],
            (0x0011, 2) => { self.regs.insert(a[0], a[1]); }
            (0x0020, 1) => self.start_load(a[0], 0, 0, usize::MAX, usize::MAX),
            (0x0021, 5) => self.start_load(a[0], a[1] as usize, a[2] as usize, a[3] as usize, a[4] as usize),
            (0x0034, 5) => self.update(&a, IMAGE_BUFFER),
            (0x0037, 7) => self.update(&a, (a[6] as u32) << 16 | a[5] as u32),
            (0x0039, 1) if a[0] == 0 => self.pending = vec![self.vcom],
            (0x0039, 2) if a[0] != 0 => self.vcom = a[1],
            _ => {}
        }
    }
    /// The size of the picture the load's coordinates are in: turned a quarter, the panel's
    /// sides swap.
    fn turned_size(&self, mode: u16) -> (usize, usize) {
        let (w, h) = (self.spec.mem_width, self.spec.mem_height);
        if mode & 1 != 0 { (h, w) } else { (w, h) }
    }
    fn start_load(&mut self, mode: u16, x: usize, y: usize, w: usize, h: usize) {
        let (tw, th) = self.turned_size(mode);
        let (w, h) = (w.min(tw.saturating_sub(x)), h.min(th.saturating_sub(y)));
        let buffer = self.lisar();
        self.load = Some(Load { mode, x, y, w, h, buffer, col: 0, row: 0 });
    }
    fn bpp(mode: u16) -> usize { match (mode >> 4) & 3 { 0 => 2, 3 => 8, _ => 4 } }
    /// A word of pixels for the load in progress.
    fn pixels(&mut self, mut l: Load, w: u16) {
        if l.row >= l.h || l.w == 0 { return; }
        let bpp = Self::bpp(l.mode);
        let per = 16 / bpp;
        let first = l.x / per * per;                       // the row's words start aligned
        let words_per_row = (l.x + l.w).div_ceil(per) - l.x / per;
        let big = l.mode & 0x100 != 0;
        let (tw, th) = self.turned_size(l.mode);
        let (pw, ph) = (self.spec.mem_width, self.spec.mem_height);
        let buf = self.memory.entry(l.buffer).or_insert_with(|| vec![0xff; pw * ph]);
        for k in 0..per {
            let tx = first + l.col * per + k;
            if tx < l.x || tx >= l.x + l.w { continue; }
            let ty = l.y + l.row;
            let shift = if big { 16 - bpp * (k + 1) } else { bpp * k };
            let v = (w >> shift) as u32 & ((1 << bpp) - 1);
            let grey = (v * 255 / ((1 << bpp) - 1)) as u8;
            // the turned picture's point on the panel (counter-clockwise quarter turns)
            let (px, py) = match l.mode & 3 { 0 => (tx, ty), 1 => (ty, tw - 1 - tx), 2 => (pw - 1 - tx, th - 1 - ty), _ => (pw - 1 - ty, tx) };
            if px < pw && py < ph { buf[py * pw + px] = grey; }
        }
        l.col += 1;
        if l.col >= words_per_row { l.col = 0; l.row += 1; }
        self.load = Some(l);
    }
    fn update(&mut self, a: &[u16], buffer: u32) {
        let (pw, ph) = (self.spec.mem_width, self.spec.mem_height);
        let (x, y) = ((a[0] as usize).min(pw), (a[1] as usize).min(ph));
        let (w, h) = ((a[2] as usize).min(pw - x), (a[3] as usize).min(ph - y));
        let mode = a[4];
        let ms = match mode { 0 => 2000, 1 => 260, 6 | 7 => 120, _ => 450 };
        self.updates.push(Update { end: self.now + ms * NS_PER_MS, area: (x, y, w, h), mode, buffer });
        self.version += 1;
    }
    fn finish(&mut self, u: Update) {
        let pw = self.spec.mem_width;
        let (x, y, w, h) = u.area;
        let buf = self.memory.get(&u.buffer);
        for row in y..y + h {
            for col in x..x + w {
                let v = buf.map_or(0xff, |b| b[row * pw + col]);
                self.shown[row * pw + col] = match u.mode { 0 => 0xff, 1 | 6 | 7 => if v >= 0x80 { 0xff } else { 0 }, _ => v & 0xf0 | v >> 4 };
            }
        }
        self.refreshes += 1;
        self.version += 1;
    }
}

impl Display for It8951 {
    fn spec(&self) -> &PanelSpec { &self.spec }
    fn frame(&self) -> Vec<u16> { self.shown.iter().map(|&g| super::rgb565(g, g, g)).collect() }
    fn version(&self) -> u64 { self.version }
    fn status(&self) -> DisplayStatus { DisplayStatus { on: self.running, sleeping: self.sleeping, frames: self.refreshes, pixels_written: self.words, resets: self.resets } }
    fn gram(&self) -> (Vec<u16>, usize, usize) {
        let (w, h) = (self.spec.mem_width, self.spec.mem_height);
        let px = match self.memory.get(&IMAGE_BUFFER) { Some(b) => b.iter().map(|&g| super::rgb565(g, g, g)).collect(), None => vec![0xffff; w * h] };
        (px, w, h)
    }
    fn report(&self) -> String {
        format!("{} updates, {} words received, {} resets; running {}, sleeping {}, LUT engines busy {}", self.refreshes, self.words, self.resets, self.running, self.sleeping, self.busy_now())
    }
    /// Loss of supply: the controller restarts with empty memory; the glass keeps its picture.
    fn reset(&mut self) {
        let shown = std::mem::take(&mut self.shown);
        let (refreshes, resets, words, now, held) = (self.refreshes, self.resets + 1, self.words, self.now, self.held);
        *self = It8951::new(self.spec);
        self.shown = shown;
        (self.refreshes, self.resets, self.words, self.now, self.held) = (refreshes, resets, words, now, held);
        self.ready_at = now + BOOT_NS;
        self.version += 1;
    }
    fn keeps_picture(&self) -> bool { true }
    fn set_dc(&mut self, _level: bool) {}
    /// No D/C line: what is clocked in is data to the interface.
    fn dc(&self) -> bool { true }
    fn deselect(&mut self) { self.phase = Phase::Preamble; self.acc = 0; self.nacc = 0; self.out.clear(); self.out_bit = 0; }
    fn write_bits(&mut self, data: &[u8], bits: usize) {
        if self.phase == Phase::Read { return; }
        for bit in super::bits_of(data, bits) { self.clock(bit); }
    }
    fn clock(&mut self, mosi: bool) -> Option<bool> {
        if self.phase == Phase::Read {
            self.out_bit += 1;
            return Some(self.out_level());
        }
        self.acc = (self.acc << 1) | mosi as u32; self.nacc += 1;
        if self.nacc == 16 { let w = self.acc as u16; self.acc = 0; self.nacc = 0; self.word(w); }
        if self.phase == Phase::Read { Some(self.out_level()) } else { None }
    }
    fn read_bits(&mut self, bits: usize) -> Vec<u8> {
        let mut v = vec![0u8; bits.div_ceil(8)];
        if self.phase != Phase::Read { return v; }
        for i in 0..bits {
            if self.out_level() { v[i / 8] |= 0x80 >> (i % 8); }
            self.out_bit += 1;
        }
        v
    }
    fn reading(&self) -> bool { self.phase == Phase::Read }
    fn out_level(&self) -> bool { self.out.get(self.out_bit / 16).is_some_and(|w| w & (0x8000 >> (self.out_bit % 16)) != 0) }
    /// HRDY: low while unpowered, in reset and booting; then high, the controller takes words
    /// at once.
    fn busy(&self) -> Option<bool> { Some(!self.held && self.now >= self.ready_at) }
    fn next_change(&self) -> Option<u64> { self.updates.iter().map(|u| u.end).chain((!self.held && self.now < self.ready_at).then_some(self.ready_at)).min() }
    fn set_alive(&mut self, alive: bool) {
        if self.held && alive { self.ready_at = self.now + BOOT_NS; }
        self.held = !alive;
    }
    fn advance(&mut self, now_ns: u64) {
        self.now = self.now.max(now_ns);
        while let Some(i) = self.updates.iter().position(|u| u.end <= self.now) {
            let u = self.updates.remove(i);
            self.finish(u);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn xfer(c: &mut It8951, words: &[u16]) {
        let bytes: Vec<u8> = words.iter().flat_map(|w| w.to_be_bytes()).collect();
        c.write_bits(&bytes, bytes.len() * 8);
        c.deselect();
    }
    /// M5EPD WriteCommand / WriteWord: preamble and word in one select each.
    fn command(c: &mut It8951, cmd: u16) { xfer(c, &[0x6000, cmd]); }
    fn word(c: &mut It8951, w: u16) { xfer(c, &[0x0000, w]); }
    /// M5EPD ReadWords: 1000h, a dummy word, then the words.
    fn read(c: &mut It8951, n: usize) -> Vec<u16> {
        c.write_bits(&[0x10, 0x00], 16);
        assert!(c.reading());
        let raw = c.read_bits(16 * (n + 1));
        c.deselect();
        raw.chunks(2).skip(1).map(|b| u16::from_be_bytes([b[0], b[1]])).collect()
    }
    fn wait(c: &mut It8951) -> u64 {
        let start = c.now;
        loop {
            command(c, 0x0010); word(c, LUTAFSR);
            if read(c, 1)[0] == 0 { return c.now - start; }
            let t = c.now + NS_PER_MS; c.advance(t);
        }
    }

    #[test]
    fn hrdy_is_low_in_reset_and_rises_after_the_boot() {
        let mut c = It8951::new(IT8951_960X540);
        c.set_alive(false);
        c.advance(500 * NS_PER_MS);
        assert_eq!(c.busy(), Some(false));
        c.set_alive(true);
        c.advance(550 * NS_PER_MS);
        assert_eq!(c.busy(), Some(false));
        c.advance(650 * NS_PER_MS);
        assert_eq!(c.busy(), Some(true));
    }

    #[test]
    fn m5gfx_init_reads_the_device_info() {
        let mut c = It8951::new(IT8951_960X540);
        command(&mut c, 0x0302);
        let info = read(&mut c, 20);
        assert_eq!(&info[..4], &[960, 540, 0x36e0, 0x0012]);
        // VCOM: set with 1, read with 0
        command(&mut c, 0x0039); word(&mut c, 1); word(&mut c, 2300);
        command(&mut c, 0x0039); word(&mut c, 0);
        assert_eq!(read(&mut c, 1), vec![2300]);
    }

    #[test]
    fn m5epd_load_and_update_a_turned_area() {
        let mut c = It8951::new(IT8951_960X540);
        command(&mut c, 0x0001);
        command(&mut c, 0x0011); word(&mut c, I80CPCR); word(&mut c, 1);
        // SetTargetMemoryAddr, then SetArea in the picture turned a quarter (M5EPD rotation 90):
        // 4 pixels at (0, 0) of the 540-wide picture, big-endian 4 bpp
        command(&mut c, 0x0011); word(&mut c, LISAR + 2); word(&mut c, 0x0012);
        command(&mut c, 0x0011); word(&mut c, LISAR); word(&mut c, 0x36e0);
        command(&mut c, 0x0021);
        for a in [0x0100 | 2 << 4 | 1, 0, 0, 4, 1] { word(&mut c, a); }
        // M5EPD writes each pixel word with write32: the data preamble and the word
        xfer(&mut c, &[0x0000, 0x0f8f]);
        command(&mut c, 0x0022);
        // UpdateArea for ROTATE_90: (y, 540 - w - x, h, w), GC16, the buffer's address
        command(&mut c, 0x0037);
        for a in [0, 536, 1, 4, 2, 0x36e0, 0x0012] { word(&mut c, a); }
        let t = wait(&mut c);
        assert!((440 * NS_PER_MS..470 * NS_PER_MS).contains(&t), "GC16 took {t} ns");
        // picture (0, 0) is panel (0, 539), picture (3, 0) panel (0, 536)
        let f = c.frame();
        assert_eq!((f[539 * 960], f[538 * 960], f[537 * 960], f[536 * 960]), (0, 0xffff, super::super::rgb565(0x88, 0x88, 0x88), 0xffff));
    }

    #[test]
    fn m5gfx_packs_an_unaligned_area_by_its_x() {
        let mut c = It8951::new(IT8951_960X540);
        command(&mut c, 0x0011); word(&mut c, LISAR + 2); word(&mut c, 0x0012);
        command(&mut c, 0x0011); word(&mut c, LISAR); word(&mut c, 0x36e0);
        // _write_args: one preamble, then the five words with chip select held
        xfer(&mut c, &[0x6000, 0x0021]);
        xfer(&mut c, &[0x0000, 0x0120, 6, 0, 3, 1]);
        // x = 6, w = 3: two words, pixels 6 and 7 in the first, 8 in the second
        xfer(&mut c, &[0x0000, 0x0000, 0x0fff]);
        command(&mut c, 0x0022);
        command(&mut c, 0x0034);
        for a in [0, 0, 960, 1, 2] { word(&mut c, a); }
        c.advance(500 * NS_PER_MS);
        let f = c.frame();
        assert_eq!(&f[4..10], &[0xffff, 0xffff, 0, 0, 0, 0xffff]);
    }
}
