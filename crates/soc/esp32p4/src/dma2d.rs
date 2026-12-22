//! The ESP32-P4's 2D-DMA (0x5008_8000): TX ("OUT") channels read blocks of pictures from memory,
//! RX ("IN") channels write them, either to each other (memory to memory) or through a pixel
//! engine — the JPEG codec or the PPA's scale-rotate-mirror and blend units — with optional color
//! conversion on the way.
//!
//! Sources: `register/hw_ver1/soc/dma2d_reg.h` and `hw_ver3/soc/dma2d_reg.h` (registers),
//! `hal/dma2d_types.h` (the descriptor), `esp_hal_dma/esp32p4/include/hal/dma2d_ll.h` (what each
//! field means to the driver), `soc/dma2d_channel.h` (the `PERI_SEL` ids), `esp_driver_dma/src/dma2d.c`
//! (channel acquisition) at ESP-IDF f0114250.
//!
//! - Channels: three TX and two RX before v3, four TX and three RX on v3 (`DMA2D_LL_GET(TX/RX_CHANS_PER_INST)`);
//!   TX channel n at 0x100 × n, RX channel n at 0x500 + 0x100 × n.
//! - Memory to memory: an RX channel with `IN_MEM_TRANS_EN` (IN_CONF0 bit 0, "enable memory trans
//!   of the same channel") takes the data of the TX channel with its own number; ESP-IDF acquires
//!   such pairs as siblings (`DMA2D_CHANNEL_FUNCTION_FLAG_SIBLING`) and gives them `PERI_SEL` ids
//!   that need not match (TX 4..7, RX 3..7).
//! - Through an engine: an RX channel whose `PERI_SEL` is 0 (JPEG), 1 (PPA SRM) or 2 (PPA blend)
//!   receives what the engine makes of the TX channels with `PERI_SEL` 0, 1 or 2 and 3 (blend
//!   background and foreground), once the engine is started (`Engines`).
//! - Color conversion on a TX channel (`OUT_COLOR_CONVERT` 0x48: input stage [5:3] — 0 RGB565 to
//!   RGB888, 1 YUV422 to YUV444, 2/3 two- and three-byte pixels as they are, 7 off; output stage
//!   [1:0] — 0 RGB888 to RGB565, 1 YUV444 to YUV422, 2 as it is), and on RX channel 0
//!   (`IN_COLOR_CONVERT` 0x54C: input [5:3] — 0 YUV422/420 to YUV444, 1/2 as they are, 7 off;
//!   output [1:0] — 0 to RGB565, 1 as it is, 2 to YUV422, 3 to YUV420); the matrix stage between them
//!   (`COLOR_3B_PROC_EN`, the parameters at 0x50..0x64) and the byte scrambles before and after it.
//!
//! Guesses: a transfer takes no time; the YUV420 layouts are not modelled (their bytes pass as
//! they are).

use esp_periph::sdmmc::DmaMemory;
use esp_periph::{Device, WriteEffect};

const OUT_CONF0: u32 = 0x00; const OUT_INT_RAW: u32 = 0x04; const OUT_INT_ENA: u32 = 0x08; const OUT_INT_ST: u32 = 0x0c; const OUT_INT_CLR: u32 = 0x10;
const LINK_CONF: u32 = 0x1c; const LINK_ADDR: u32 = 0x20; const STATE: u32 = 0x24; const OUT_EOF_DES_ADDR: u32 = 0x28;
const OUT_PERI_SEL: u32 = 0x38; const OUT_COLOR_CONVERT: u32 = 0x48; const OUT_SCRAMBLE: u32 = 0x4c; const OUT_COLOR_PARAM: u32 = 0x50;
const IN_BASE: u32 = 0x500;
const IN_CONF0: u32 = 0x00; const IN_SUC_EOF_DES_ADDR: u32 = 0x28; const IN_PERI_SEL: u32 = 0x3c;
const IN_COLOR_CONVERT: u32 = 0x4c; const IN_SCRAMBLE: u32 = 0x50; const IN_COLOR_PARAM: u32 = 0x54;
const OUTLINK_START: u32 = 1 << 21; const INLINK_START: u32 = 1 << 22;
const OUT_RST: u32 = 1 << 0; const IN_MEM_TRANS_EN: u32 = 1 << 0; const IN_RST: u32 = 1 << 3; const IN_DSCR_PORT_EN: u32 = 1 << 11;
// interrupt bits: done 0, eof 1 (in: suc_eof), total eof 3 (out)
const INT_DONE: u32 = 1; const INT_EOF: u32 = 2; const OUT_TOTAL_EOF: u32 = 8;

/// The pixel engines the 2D-DMA feeds: JPEG (`PERI_SEL` 0) and the PPA (1: scale-rotate-mirror,
/// 2: blend). An engine takes the pictures of its TX channels and makes the RX channel's.
pub trait Engines {
    /// Whether engine `sel` has been started and waits for its data.
    fn started(&self, sel: u32) -> bool;
    /// Run engine `sel` on its inputs (one per TX `PERI_SEL` it reads, in `PERI_SEL` order: for
    /// blend the background, then the foreground; missing for a fill) and give back the picture
    /// for the RX channel's blocks.
    fn process(&mut self, sel: u32, inputs: &[Picture]) -> Picture;
}

/// No engines: only memory-to-memory transfers.
#[derive(emu_snap::Snap)]
pub struct NoEngines;
impl Engines for NoEngines {
    fn started(&self, _: u32) -> bool { false }
    fn process(&mut self, _: u32, _: &[Picture]) -> Picture { Picture::default() }
}

/// The pixels a TX channel read, as a block `w` × `h` of `bytes2` / 2 bytes per pixel (after its
/// color conversion).
#[derive(Clone, Debug, Default, emu_snap::Snap)]
pub struct Picture { pub data: Vec<u8>, pub w: usize, pub h: usize, pub bytes2: usize }

/// A 2D-DMA descriptor (`dma2d_descriptor_t`, 24 bytes).
#[derive(Clone, Copy, Debug, emu_snap::Snap)]
struct Desc2d { w0: u32, w1: u32, w2: u32, buf: u32, next: u32 }
impl Desc2d {
    fn read(mem: &mut dyn DmaMemory, a: u32) -> Option<Desc2d> {
        let mut d = [0u8; 20];
        if a == 0 || !mem.read(a, &mut d) { return None; }
        let w = |o: usize| u32::from_le_bytes(d[o..o + 4].try_into().unwrap());
        Some(Desc2d { w0: w(0), w1: w(4), w2: w(8), buf: w(12), next: w(16) })
    }
    fn two_d(&self) -> bool { self.w0 & 1 << 29 != 0 }
    fn eof(&self) -> bool { self.w0 & 1 << 30 != 0 }
    /// bytes per pixel × 2 (`pbyte`: 0.5, 1, 1.5, 2, 3, 4)
    fn bytes2(&self) -> usize { [1, 2, 3, 4, 6, 8].get(((self.w1 >> 28) & 0xf) as usize).copied().unwrap_or(2) }
    /// (x, y, block width, block height, picture width, picture height)
    fn block(&self) -> (usize, usize, usize, usize, usize, usize) {
        let (vb, hb) = ((self.w0 & 0x3fff) as usize, ((self.w0 >> 14) & 0x3fff) as usize);
        let (va, ha) = ((self.w1 & 0x3fff) as usize, ((self.w1 >> 14) & 0x3fff) as usize);
        let (y, x) = ((self.w2 & 0x3fff) as usize, ((self.w2 >> 14) & 0x3fff) as usize);
        (x, y, hb, vb, ha, va)
    }
    /// The rows of the block: (address, bytes). A 1D descriptor is one row, with a length of
    /// `hb | ha << 14` bytes, which a TX channel sends, and a size of `vb | va << 14`, which an RX
    /// channel has room for (the descriptors of ESP-IDF's `test_apps/dma2d`).
    fn rows(&self, rx: bool) -> Vec<(u32, usize)> {
        let (x, y, hb, vb, ha, va) = self.block();
        if !self.two_d() { return vec![(self.buf, if rx { vb | va << 14 } else { hb | ha << 14 })]; }
        let b2 = self.bytes2();
        (0..vb).map(|r| (self.buf + (((y + r) * ha + x) * b2 / 2) as u32, hb * b2 / 2)).collect()
    }
}

#[derive(emu_snap::Snap)]
pub struct Dma2d { regs: Vec<u32>, tx: usize, rx: usize, debug: bool }

impl Default for Dma2d { fn default() -> Self { Self::new(false) } }

fn rgb565_to_888(p: u16) -> [u8; 3] {
    let (r, g, b) = ((p >> 11) & 0x1f, (p >> 5) & 0x3f, p & 0x1f);
    // byte 0 is blue, as the 2D-DMA stores RGB888 (B, G, R in memory order); a channel's low bits
    // are filled with its own low bits, as ESP-IDF's DMA2D_M2M_1D_RGB565_to_RGB888 expects of silicon
    [((b << 3) | (b & 7)) as u8, ((g << 2) | (g & 3)) as u8, ((r << 3) | (r & 7)) as u8]
}
fn rgb888_to_565(p: &[u8]) -> [u8; 2] {
    let v = (p[2] as u16 >> 3) << 11 | (p[1] as u16 >> 2) << 5 | p[0] as u16 >> 3;
    v.to_le_bytes()
}
/// The scramble orders of `SCRAMBLE_SEL_*` (0: BYTE2-1-0 as it is, 1: BYTE2-0-1, 2: BYTE1-0-2,
/// 3: BYTE1-2-0, 4: BYTE0-2-1, 5: BYTE0-1-2): which input byte goes to output bytes 2, 1, 0.
fn scramble(p: &mut [u8], sel: u32) {
    if p.len() < 3 { return; }
    let [b0, b1, b2] = [p[0], p[1], p[2]];
    let (o2, o1, o0) = match sel { 1 => (b2, b0, b1), 2 => (b1, b0, b2), 3 => (b1, b2, b0), 4 => (b0, b2, b1), 5 => (b0, b1, b2), _ => (b2, b1, b0) };
    p[0] = o0; p[1] = o1; p[2] = o2;
}
/// The matrix stage: three rows of (a, b, c, d) in the parameter registers (two words a row:
/// a [9:0], b [20:10] in the first, c [9:0], d [27:10] in the second, two's complement; the
/// coefficients scaled by 256), applied to the three bytes of a pixel as `out = (a·p2 + b·p1 +
/// c·p0 + d) >> 8` (byte 2 the first component).
fn matrix(p: &mut [u8], params: &[u32; 6]) {
    let s = |v: u32, bits: u32| ((v << (32 - bits)) as i32 >> (32 - bits)) as i64;
    let row = |i: usize| (s(params[2 * i] & 0x3ff, 10), s((params[2 * i] >> 10) & 0x7ff, 11), s(params[2 * i + 1] & 0x3ff, 10), s((params[2 * i + 1] >> 10) & 0x3ffff, 18));
    let (x2, x1, x0) = (p[2] as i64, p[1] as i64, p[0] as i64);
    let out: Vec<u8> = (0..3).map(|i| { let (a, b, c, d) = row(i); ((a * x2 + b * x1 + c * x0 + d) >> 8).clamp(0, 255) as u8 }).collect();
    p[2] = out[0]; p[1] = out[1]; p[0] = out[2];
}

/// YUV422 (two pixels in four bytes, Y0 U Y1 V) to YUV444 (three bytes a pixel, Y in byte 2 as R
/// is in RGB888, then U, then V in byte 0), and back. The byte order of YUV444 in the pipeline is
/// a guess consistent with the matrix parameters (`DMA2D_COLOR_SPACE_CONV_PARAM_YUV2RGB_*`: the
/// first coefficient multiplies Y).
fn yuv422_to_444(d: &[u8]) -> Vec<u8> { d.chunks_exact(4).flat_map(|q| [q[3], q[1], q[0], q[3], q[1], q[2]]).collect() }
fn yuv444_to_422(d: &[u8]) -> Vec<u8> { d.chunks_exact(6).flat_map(|q| [q[2], q[1], q[5], q[0]]).collect() }

impl Dma2d {
    /// The 2D-DMA of silicon before v3 (`v3` false) or of v3, with its extra channels.
    pub fn new(v3: bool) -> Self { Dma2d { regs: vec![0; 0x400], tx: if v3 { 4 } else { 3 }, rx: if v3 { 3 } else { 2 }, debug: false } }
    fn r(&self, off: u32) -> u32 { self.regs[(off / 4) as usize] }
    fn set(&mut self, off: u32, v: u32) { self.regs[(off / 4) as usize] = v; }
    fn out(ch: usize, off: u32) -> u32 { 0x100 * ch as u32 + off }
    fn inn(ch: usize, off: u32) -> u32 { IN_BASE + 0x100 * ch as u32 + off }
    /// A channel register the model uses.
    fn used(&self, off: u32) -> bool {
        let o = off & 0xff;
        if off < 0x100 * self.tx as u32 {
            matches!(o, OUT_CONF0 | OUT_INT_RAW | OUT_INT_ENA | LINK_CONF | LINK_ADDR | OUT_EOF_DES_ADDR | OUT_PERI_SEL | OUT_COLOR_CONVERT | OUT_SCRAMBLE) || (OUT_COLOR_PARAM..OUT_COLOR_PARAM + 24).contains(&o)
        } else if (IN_BASE..IN_BASE + 0x100 * self.rx as u32).contains(&off) {
            matches!(o, IN_CONF0 | OUT_INT_RAW | OUT_INT_ENA | LINK_CONF | LINK_ADDR | IN_SUC_EOF_DES_ADDR | IN_PERI_SEL | IN_COLOR_CONVERT | IN_SCRAMBLE) || (IN_COLOR_PARAM..IN_COLOR_PARAM + 24).contains(&o)
        } else { false }
    }
    /// Asserted sources, in the order of the interrupt matrix: IN ch0, IN ch1, OUT ch0..2, then
    /// on v3 IN ch2 and OUT ch3 (sources 133 and 134, `soc/interrupts.h`).
    pub fn irq_bits(&self) -> u64 {
        let st = |o: u32| self.r(o) & self.r(o + 4) != 0; // raw at +4, ena at +8: raw & ena
        let ins = |c: usize| c < self.rx && st(Self::inn(c, OUT_INT_RAW));
        let outs = |c: usize| c < self.tx && st(Self::out(c, OUT_INT_RAW));
        (ins(0) as u64) | (ins(1) as u64) << 1 | (outs(0) as u64) << 2 | (outs(1) as u64) << 3 | (outs(2) as u64) << 4
            | (ins(2) as u64) << 5 | (outs(3) as u64) << 6
    }
    pub fn pending(&self) -> bool { (0..self.rx).any(|c| self.r(Self::inn(c, LINK_CONF)) & INLINK_START != 0) }

    /// Run every transfer whose channels (and engine) are all started.
    pub fn run(&mut self, mem: &mut dyn DmaMemory, engines: &mut dyn Engines) {
        for rx in 0..self.rx {
            if self.r(Self::inn(rx, LINK_CONF)) & INLINK_START == 0 { continue; }
            let started = |d: &Self, t: usize| d.r(Self::out(t, LINK_CONF)) & OUTLINK_START != 0;
            let mut size = None;
            let data = if self.r(Self::inn(rx, IN_CONF0)) & IN_MEM_TRANS_EN != 0 {
                // memory to memory: the TX channel of the same number
                if rx >= self.tx || !started(self, rx) { continue; }
                let p = self.gather(rx, mem);
                if self.debug { eprintln!("[dma2d] tx{rx} -> rx{rx}: {} bytes", p.data.len()); }
                self.finish_tx(rx);
                p.data
            } else {
                let sel = self.r(Self::inn(rx, IN_PERI_SEL)) & 7;
                // the TX ids an engine reads: JPEG 0, SRM 1, blend 2 (background) and 3 (foreground)
                let wants: &[u32] = match sel { 0 => &[0], 1 => &[1], 2 => &[2, 3], _ => continue };
                if !engines.started(sel) { continue; }
                let txs: Vec<Option<usize>> = wants.iter().map(|&w| (0..self.tx).find(|&t| started(self, t) && self.r(Self::out(t, OUT_PERI_SEL)) & 7 == w)).collect();
                // blend reads both pictures, unless it fills (no TX channel at all)
                if sel != 2 && txs.iter().any(|t| t.is_none()) { continue; }
                if sel == 2 && txs.iter().filter(|t| t.is_some()).count() == 1 { continue; }
                let inputs: Vec<Picture> = txs.iter().flatten().map(|&t| self.gather(t, mem)).collect();
                for &t in txs.iter().flatten() { self.finish_tx(t); }
                let out = engines.process(sel, &inputs);
                if self.debug { eprintln!("[dma2d] engine {sel} ({} inputs) -> rx{rx}: {}x{} ({} bytes)", inputs.len(), out.w, out.h, out.data.len()); }
                size = Some((out.w, out.h, out.bytes2));
                out.data
            };
            let data = self.rx_convert(rx, data);
            // in descriptor-port mode (the PPA's SRM output) the block is as large as the engine's
            // picture, in its pixel size, and the descriptor's own block size is written back
            // (`ppa_srm.c`: "vb_size, hb_length can be any value (auto writeback)", "pbyte can be
            // any value")
            let port = self.r(Self::inn(rx, IN_CONF0)) & IN_DSCR_PORT_EN != 0;
            self.scatter(rx, mem, &data, if port { size } else { None });
        }
    }

    /// Read a TX channel's blocks and convert their colors.
    fn gather(&mut self, tx: usize, mem: &mut dyn DmaMemory) -> Picture {
        let mut p = Picture::default();
        let mut a = self.r(Self::out(tx, LINK_ADDR));
        let mut last = a;
        for _ in 0..4096 {
            let Some(d) = Desc2d::read(mem, a) else { break };
            for (addr, n) in d.rows(false) { let mut b = vec![0; n]; mem.read(addr, &mut b); p.data.extend(b); }
            let (_, _, hb, vb, _, _) = d.block();
            if d.two_d() { p.w = hb; p.h += vb; } else { p.w = p.data.len(); p.h = 1; }
            p.bytes2 = if d.two_d() { d.bytes2() } else { 2 };
            last = a;
            if d.eof() { break; }
            a = d.next;
        }
        self.set(Self::out(tx, OUT_EOF_DES_ADDR), last);
        self.tx_convert(tx, p)
    }
    fn finish_tx(&mut self, tx: usize) {
        let c = Self::out(tx, LINK_CONF);
        self.set(c, self.r(c) & !OUTLINK_START);
        let i = Self::out(tx, OUT_INT_RAW);
        self.set(i, self.r(i) | INT_DONE | INT_EOF | OUT_TOTAL_EOF);
    }

    fn params(&self, base: u32) -> [u32; 6] { std::array::from_fn(|i| self.r(base + 4 * i as u32)) }

    /// TX color conversion: input stage, matrix, output stage, with the scrambles around the matrix.
    fn tx_convert(&self, tx: usize, mut p: Picture) -> Picture {
        let cc = self.r(Self::out(tx, OUT_COLOR_CONVERT));
        let (input, proc, output) = ((cc >> 3) & 7, cc & 4 != 0, cc & 3);
        if input == 7 { return p; }
        let sc = self.r(Self::out(tx, OUT_SCRAMBLE));
        let params = self.params(Self::out(tx, OUT_COLOR_PARAM));
        // to three bytes a pixel
        let mut px: Vec<u8> = match input {
            0 => p.data.chunks_exact(2).flat_map(|c| rgb565_to_888(u16::from_le_bytes([c[0], c[1]]))).collect(),
            1 => yuv422_to_444(&p.data),
            2 => return p,                      // other two-byte pixels pass
            _ => std::mem::take(&mut p.data),
        };
        for q in px.chunks_exact_mut(3) {
            scramble(q, sc & 7);
            if proc { matrix(q, &params); }
            scramble(q, (sc >> 3) & 7);
        }
        p.data = match output { 0 => px.chunks_exact(3).flat_map(rgb888_to_565).collect(), 1 => yuv444_to_422(&px), _ => px };
        p.bytes2 = match output { 0 | 1 => 4, _ => 6 };
        p
    }

    /// RX color conversion (channel 0 only).
    fn rx_convert(&self, rx: usize, data: Vec<u8>) -> Vec<u8> {
        if rx != 0 { return data; }
        let cc = self.r(Self::inn(rx, IN_COLOR_CONVERT));
        let (input, proc, output) = ((cc >> 3) & 7, cc & 4 != 0, cc & 3);
        if input == 7 { return data; }
        let sc = self.r(Self::inn(rx, IN_SCRAMBLE));
        let params = self.params(Self::inn(rx, IN_COLOR_PARAM));
        let mut px = match input { 0 => yuv422_to_444(&data), _ => data };
        for q in px.chunks_exact_mut(3) {
            scramble(q, sc & 7);
            if proc { matrix(q, &params); }
            scramble(q, (sc >> 3) & 7);
        }
        match output { 0 => px.chunks_exact(3).flat_map(rgb888_to_565).collect(), 2 => yuv444_to_422(&px), _ => px }
    }

    /// Spread the bytes over an RX channel's blocks; its descriptors go back to the CPU.
    fn scatter(&mut self, rx: usize, mem: &mut dyn DmaMemory, data: &[u8], block: Option<(usize, usize, usize)>) {
        let mut pos = 0;
        let mut a = self.r(Self::inn(rx, LINK_ADDR));
        let mut last = a;
        for _ in 0..4096 {
            let Some(mut d) = Desc2d::read(mem, a) else { break };
            if let Some((w, h, b2)) = block {
                d.w0 = (d.w0 & !0x0fff_ffff) | (h as u32 & 0x3fff) | (w as u32 & 0x3fff) << 14;
                let pbyte = [1, 2, 3, 4, 6, 8].iter().position(|&x| x == b2).unwrap_or(3) as u32;
                d.w1 = (d.w1 & !(0xf << 28)) | pbyte << 28;
            }
            let from = pos;
            for (addr, n) in d.rows(true) {
                let n = n.min(data.len() - pos);
                mem.write(addr, &data[pos..pos + n]);
                pos += n;
            }
            // the bytes received
            if !d.two_d() {
                let n = (pos - from) as u32;
                d.w0 = d.w0 & !(0x3fff << 14) | (n & 0x3fff) << 14;
                d.w1 = d.w1 & !(0x3fff << 14) | (n >> 14 & 0x3fff) << 14;
                mem.write(a + 4, &d.w1.to_le_bytes());
            }
            mem.write(a, &(d.w0 & !(1 << 31)).to_le_bytes());
            last = a;
            if d.eof() || pos >= data.len() { break; }
            a = d.next;
        }
        if self.debug { eprintln!("[dma2d] rx{rx}: {pos} of {} bytes written", data.len()); }
        self.set(Self::inn(rx, IN_SUC_EOF_DES_ADDR), last);
        let c = Self::inn(rx, LINK_CONF);
        self.set(c, self.r(c) & !INLINK_START);
        let i = Self::inn(rx, OUT_INT_RAW);
        self.set(i, self.r(i) | INT_DONE | INT_EOF);
    }
}

impl Device for Dma2d {
    fn read(&mut self, off: u32) -> u32 {
        let is_ch = |o: u32| (o < 0x100 * self.tx as u32) || (IN_BASE..IN_BASE + 0x100 * self.rx as u32).contains(&o);
        // INT_ST = RAW & ENA, for OUT channels at 0x0c, IN channels at 0x50c
        if off < 0x1000 && off & 0xff == OUT_INT_ST && is_ch(off) { return self.r(off - 8) & self.r(off - 4); }
        // OUT_STATE (0x24) and IN_STATE (0x524): RESET_AVAIL (bit 24 out, bit 23 in; reset value
        // 1) says the channel may be reset safely, which ESP-IDF waits for before it resets one.
        // Transfers end at once here, so a channel is always idle.
        if off < IN_BASE && off & 0xff == STATE { return self.r(off) | 1 << 24; }
        if (IN_BASE..0xa00).contains(&off) && off & 0xff == STATE { return self.r(off) | 1 << 23; }
        if self.used(off) { self.r(off) } else if off < 0x1000 { esp_periph::mmio::unmodelled(); self.r(off) } else { esp_periph::mmio::unmodelled(); 0 }
    }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect {
        if off >= 0x1000 { esp_periph::mmio::unmodelled(); return WriteEffect::NONE; }
        let is_ch = (off < 0x100 * self.tx as u32) || (IN_BASE..IN_BASE + 0x100 * self.rx as u32).contains(&off);
        if is_ch && off & 0xff == OUT_INT_CLR {
            self.regs[((off - 0xc) / 4) as usize] &= !v;
        } else if is_ch && off & 0xff == OUT_CONF0 && off < IN_BASE && v & OUT_RST != 0 {
            // a channel reset stops its link
            self.set(off, v & !OUT_RST);
            self.set(off + LINK_CONF, self.r(off + LINK_CONF) & !OUTLINK_START);
        } else if is_ch && off & 0xff == IN_CONF0 && off >= IN_BASE && v & IN_RST != 0 {
            self.set(off, v & !IN_RST);
            self.set(off + LINK_CONF, self.r(off + LINK_CONF) & !INLINK_START);
        } else {
            if !self.used(off) { esp_periph::mmio::unmodelled(); }
            self.set(off, v);
        }
        WriteEffect::NONE
    }
    fn irq_sources(&self) -> u64 { self.irq_bits() & 0x1f }
    fn debug(&mut self, on: bool) { self.debug = on; }
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Ram(Vec<u8>);
    impl DmaMemory for Ram {
        fn read(&mut self, a: u32, b: &mut [u8]) -> bool { let a = a as usize; b.copy_from_slice(&self.0[a..a + b.len()]); true }
        fn write(&mut self, a: u32, d: &[u8]) -> bool { let a = a as usize; self.0[a..a + d.len()].copy_from_slice(d); true }
    }
    fn put(m: &mut Ram, a: usize, words: &[u32]) { for (i, w) in words.iter().enumerate() { m.0[a + 4 * i..a + 4 * i + 4].copy_from_slice(&w.to_le_bytes()); } }
    const PB2: u32 = 3 << 28; const PB3: u32 = 4 << 28; const TWO_D: u32 = 1 << 29;
    fn desc(vb: u32, hb: u32, va: u32, ha: u32, y: u32, x: u32, buf: u32, pb: u32) -> [u32; 5] {
        [vb | hb << 14 | TWO_D | 1 << 30 | 1 << 31, va | ha << 14 | pb, y | x << 14, buf, 0]
    }

    #[test]
    fn channels_may_always_be_reset() {
        let mut d = Dma2d::new(true);
        assert_eq!(d.read(0x24) & 1 << 24, 1 << 24);
        assert_eq!(d.read(0x324) & 1 << 24, 1 << 24);
        assert_eq!(d.read(IN_BASE + 0x224) & 1 << 23, 1 << 23);
    }

    /// ESP-IDF's sibling channels: TX 1 and RX 1, PERI_SEL 4 and 3, RX with MEM_TRANS_EN.
    #[test]
    fn memory_to_memory_pairs_channels_of_the_same_number() {
        let mut m = Ram(vec![0; 0x4000]);
        // a 2 × 2 block of 2-byte pixels from (1, 1) of a 4 × 4 picture to (0, 0)
        put(&mut m, 0x200, &desc(2, 2, 4, 4, 1, 1, 0x2000, PB2));
        put(&mut m, 0x300, &desc(2, 2, 4, 4, 0, 0, 0x3000, PB2));
        for i in 0..32 { m.0[0x2000 + i] = 100 + i as u8; }
        let mut d = Dma2d::new(false);
        d.write(Dma2d::out(1, OUT_PERI_SEL), 4); d.write(Dma2d::inn(1, IN_PERI_SEL), 3);
        d.write(Dma2d::inn(1, IN_CONF0), IN_MEM_TRANS_EN);
        d.write(Dma2d::out(1, LINK_ADDR), 0x200); d.write(Dma2d::inn(1, LINK_ADDR), 0x300);
        d.write(Dma2d::inn(1, OUT_INT_ENA), INT_EOF);
        d.write(Dma2d::inn(1, LINK_CONF), INLINK_START);
        assert!(d.pending());
        d.run(&mut m, &mut NoEngines);
        assert!(d.pending(), "waits for its TX channel");
        d.write(Dma2d::out(1, LINK_CONF), OUTLINK_START);
        d.run(&mut m, &mut NoEngines);
        assert!(!d.pending());
        // row 1 of the source starts at byte 8, x = 1 adds 2 bytes
        assert_eq!(&m.0[0x3000..0x3004], &[110, 111, 112, 113]);
        assert_eq!(&m.0[0x3008..0x300c], &[118, 119, 120, 121]);
        assert_eq!(d.irq_bits() & 2, 2, "RX channel 1's EOF");
        assert_eq!(m.0[0x303] & 0x80, 0, "the descriptor went back to the CPU");
    }

    #[test]
    fn rgb565_becomes_rgb888_on_the_way() {
        let mut m = Ram(vec![0; 0x4000]);
        put(&mut m, 0x200, &desc(1, 2, 1, 2, 0, 0, 0x2000, PB2));
        put(&mut m, 0x300, &desc(1, 2, 1, 2, 0, 0, 0x3000, PB3));
        m.0[0x2000..0x2004].copy_from_slice(&[0x00, 0xf8, 0x1f, 0x00]); // red, blue
        let mut d = Dma2d::new(true);
        d.write(Dma2d::out(2, OUT_COLOR_CONVERT), 2); // input 0: RGB565 -> RGB888, output 2: as it is
        d.write(Dma2d::inn(2, IN_CONF0), IN_MEM_TRANS_EN);
        d.write(Dma2d::out(2, LINK_ADDR), 0x200); d.write(Dma2d::inn(2, LINK_ADDR), 0x300);
        d.write(Dma2d::out(2, LINK_CONF), OUTLINK_START); d.write(Dma2d::inn(2, LINK_CONF), INLINK_START);
        d.write(Dma2d::inn(2, OUT_INT_ENA), INT_EOF);
        d.run(&mut m, &mut NoEngines);
        assert_eq!(&m.0[0x3000..0x3006], &[0, 0, 0xff, 0xff, 0, 0]);
        assert_eq!(d.irq_bits() >> 5 & 1, 1, "v3's RX channel 2 is source 133");
    }
}
