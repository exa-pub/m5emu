//! The ESP32-P4's display path: the MIPI-DSI host (Synopsys DesignWare DSI host at 0x500A_0000)
//! with Espressif's bridge (0x500A_0800), the DW_GDMA AXI DMA controller (0x5008_1000) that
//! feeds the bridge one frame at a time, and the 2D-DMA (0x5008_8000) that copies drawn areas into
//! the frame buffer.
//!
//! Sources: `register/hw_ver3/soc/mipi_dsi_host_struct.h`, `mipi_dsi_bridge_reg.h`,
//! `dw_gdma_reg.h`, `dma2d_reg.h`, `hal/dma2d_types.h` (the descriptor), `reg_base.h` and
//! `ld/esp32p4.peripherals.ld` (ESP-IDF 2ef4b3a9); how ESP-IDF drives them: `mipi_dsi_hal.c`,
//! `esp_lcd_mipi_dsi_bus.c`, `esp_lcd_panel_dpi.c`, `dw_gdma.c`, `async_color_convert_dma2d.c`.
//!
//! What the model does: the D-PHY locks and its lanes stop as soon as it is powered; packets
//! written through the generic interface (`GEN_HDR`, `GEN_PLD_DATA`) go to the panel as DSI
//! packets, and a read packet's answer comes back through the read FIFO. A DW_GDMA channel that
//! is enabled walks its linked list and hands the frame to the panel a frame time (60 Hz) later,
//! with the block-done interrupts the driver re-arms the list on. The 2D-DMA copies a TX
//! descriptor's block into an RX descriptor's block at once. Guesses: transfers take no bus
//! time; the frame period does not follow the configured pixel clock; color conversion in the
//! 2D-DMA is not modelled (ESP-IDF's frame buffer copy uses the same format on both sides).

use esp_periph::sdmmc::DmaMemory;
use esp_periph::{Device, WriteEffect};
use std::collections::VecDeque;

// ---------------------------------------------------------------- DSI host and bridge

const GEN_HDR: u32 = 0x6c; const GEN_PLD_DATA: u32 = 0x70; const CMD_PKT_STATUS: u32 = 0x74;
const PHY_RSTZ: u32 = 0xa0; const PHY_STATUS: u32 = 0xb0; const INT_ST0: u32 = 0xbc; const INT_ST1: u32 = 0xc0;
const VID_PKT_SIZE: u32 = 0x3c; const VID_VACTIVE_LINES: u32 = 0x60;
const BRG_DPI_CONFIG_UPDATE: u32 = 0x844;

/// A packet on the link, for the board: (data type, payload; for short packets the two
/// parameter bytes, for long ones the payload).
pub type DsiPacket = (u8, Vec<u8>);

pub struct Dsi {
    regs: Vec<u32>,
    pld_w: Vec<u8>,
    rd: VecDeque<u8>,
    /// a packet written through the generic interface, for the bus to hand to the board
    pub out: Option<DsiPacket>,
    /// the largest answer the panel may give (Set Maximum Return Packet Size, 37h)
    pub max_return: usize,
    debug: bool,
}

impl Default for Dsi { fn default() -> Self { Self::new() } }

/// Long packets carry a word count and a payload (MIPI DSI v1.3 § 8.7: data types with bit 3 set
/// in the low nibble, 0x09 and above with the low nibble 9, D, E).
fn is_long(dt: u8) -> bool { matches!(dt & 0x3f, 0x09 | 0x19 | 0x29 | 0x39 | 0x0e | 0x1e | 0x2e | 0x3e | 0x0c | 0x1c | 0x2c | 0x3d | 0x0d) }
/// Read requests: generic reads (0x04, 0x14, 0x24) and DCS read (0x06).
fn is_read(dt: u8) -> bool { matches!(dt & 0x3f, 0x04 | 0x14 | 0x24 | 0x06) }

impl Dsi {
    pub fn new() -> Self { Dsi { regs: vec![0; 0x400], pld_w: Vec::new(), rd: VecDeque::new(), out: None, max_return: 1, debug: false } }
    fn r(&self, off: u32) -> u32 { self.regs[(off / 4) as usize] }
    /// The active video area the host was told: (pixels per line, lines).
    pub fn video_size(&self) -> (u32, u32) { (self.r(VID_PKT_SIZE) & 0x3fff, self.r(VID_VACTIVE_LINES) & 0x3fff) }
    /// The answer to a read packet.
    pub fn respond(&mut self, data: &[u8]) {
        if data.is_empty() { self.regs[(INT_ST1 / 4) as usize] |= 1 << 1; } // to_lp_rx: nobody answered
        self.rd.extend(data);
    }
    fn cmd_pkt_status(&self) -> u32 {
        // gen_cmd_empty, gen_pld_w_empty, gen_pld_r_empty (bits 0, 2, 4); the buffers too (16, 18)
        0b1 | 0b100 | if self.rd.is_empty() { 0b1_0000 } else { 0 } | 1 << 16 | 1 << 18
    }
}

impl Device for Dsi {
    fn read(&mut self, off: u32) -> u32 {
        match off {
            CMD_PKT_STATUS => self.cmd_pkt_status(),
            GEN_PLD_DATA => { let mut w = [0u8; 4]; for b in &mut w { *b = self.rd.pop_front().unwrap_or(0); } u32::from_le_bytes(w) }
            // the PHY locks and its lanes stop once it is out of reset (PHY_RSTZ: shutdownz, rstz)
            PHY_STATUS => if self.r(PHY_RSTZ) & 3 == 3 { 0x1bd } else { 0 },
            // the interrupt registers clear on read
            INT_ST0 | INT_ST1 => std::mem::take(&mut self.regs[(off / 4) as usize]),
            BRG_DPI_CONFIG_UPDATE => 0,
            _ if off < 0x1000 => self.r(off),
            _ => 0,
        }
    }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect {
        match off {
            GEN_PLD_DATA => self.pld_w.extend_from_slice(&v.to_le_bytes()),
            GEN_HDR => {
                let dt = (v & 0x3f) as u8;
                let (ls, ms) = ((v >> 8) as u8, (v >> 16) as u8);
                let data = if is_long(dt) {
                    let wc = (ls as usize) | (ms as usize) << 8;
                    let mut p = std::mem::take(&mut self.pld_w);
                    p.resize(wc, 0);
                    p
                } else { vec![ls, ms] };
                if self.debug { eprintln!("[dsi] packet {:#04x} {:02x?}", dt, &data[..data.len().min(16)]); }
                if is_read(dt) { self.rd.clear(); }
                self.out = Some((dt, data));
            }
            _ if off < 0x1000 => self.regs[(off / 4) as usize] = v,
            _ => {}
        }
        WriteEffect::NONE
    }
    fn debug(&mut self, on: bool) { self.debug = on; }
}

// ---------------------------------------------------------------- DW_GDMA

const DMAC_CFG: u32 = 0x10; const DMAC_CHEN0: u32 = 0x18; const DMAC_INTSTATUS: u32 = 0x30;
const DMAC_RESET: u32 = 0x58;
const CH_LLP: u32 = 0x28; const CH_INTSTATUS_ENABLE: u32 = 0x80; const CH_INTSTATUS: u32 = 0x88;
const CH_INTSIGNAL_ENABLE: u32 = 0x90; const CH_INTCLEAR: u32 = 0x98;
const BLOCK_TFR_DONE: u32 = 1; const DMA_TFR_DONE: u32 = 2;
pub const GDMA_CHANNELS: usize = 4;

pub struct DwGdma {
    regs: Vec<u32>,
    /// CPU cycles left until each enabled channel's transfer completes
    busy: [Option<u64>; GDMA_CHANNELS],
    pub frame_cycles: u64,
}

impl DwGdma {
    pub fn new(cpu_hz: u64) -> Self { DwGdma { regs: vec![0; 0x400], busy: [None; GDMA_CHANNELS], frame_cycles: cpu_hz / 60 } }
    fn r(&self, off: u32) -> u32 { self.regs[(off / 4) as usize] }
    fn ch(n: usize, off: u32) -> u32 { 0x100 * (n as u32 + 1) + off }
    pub fn irq(&self) -> bool {
        self.r(DMAC_CFG) & 2 != 0 && (0..GDMA_CHANNELS).any(|n| self.r(Self::ch(n, CH_INTSTATUS)) & self.r(Self::ch(n, CH_INTSIGNAL_ENABLE)) != 0)
    }
    /// Let `cycles` pass; a channel whose transfer is due walks its linked list. Returns the
    /// bytes it moved (a frame, for the DSI bridge) when one finished.
    pub fn advance(&mut self, cycles: u64, mem: &mut dyn DmaMemory) -> Option<Vec<u8>> {
        let mut frame = None;
        for n in 0..GDMA_CHANNELS {
            let Some(left) = self.busy[n] else { continue };
            if left > cycles { self.busy[n] = Some(left - cycles); continue; }
            self.busy[n] = None;
            frame = Some(self.transfer(n, mem));
        }
        frame
    }
    pub fn next_deadline(&self) -> Option<u64> { self.busy.iter().flatten().min().copied() }
    /// The linked list from LLP (DW_axi_dmac LLI: SAR at 0x00, BLOCK_TS at 0x10, LLP at 0x18,
    /// CTL at 0x20; CTL bit 63 valid, 62 last, 58 interrupt on completion).
    fn transfer(&mut self, n: usize, mem: &mut dyn DmaMemory) -> Vec<u8> {
        let mut data = Vec::new();
        let mut lli = self.r(Self::ch(n, CH_LLP)) & !0x3f;
        let mut status = 0;
        for _ in 0..4096 {
            let mut d = [0u8; 0x28];
            if lli == 0 || !mem.read(lli, &mut d) { break; }
            let w = |o: usize| u32::from_le_bytes(d[o..o + 4].try_into().unwrap());
            let (sar, ts, llp, ctl_lo, ctl_hi) = (w(0), w(0x10), w(0x18), w(0x20), w(0x24));
            if ctl_hi & 1 << 31 == 0 { break; }
            let width = 1usize << ((ctl_lo >> 8) & 7);
            let mut buf = vec![0; (ts as usize + 1) * width];
            mem.read(sar, &mut buf);
            data.extend_from_slice(&buf);
            // the controller clears the valid bit of an item it has done
            mem.write(lli + 0x24, &(ctl_hi & !(1 << 31)).to_le_bytes());
            if ctl_hi & 1 << 26 != 0 { status |= BLOCK_TFR_DONE; }
            if ctl_hi & 1 << 30 != 0 { break; }
            lli = llp & !0x3f;
        }
        status |= DMA_TFR_DONE;
        let i = (Self::ch(n, CH_INTSTATUS) / 4) as usize;
        self.regs[i] |= status & self.r(Self::ch(n, CH_INTSTATUS_ENABLE));
        // the channel is done: its enable bit drops
        self.regs[(DMAC_CHEN0 / 4) as usize] &= !(1 << n);
        data
    }
}

impl Device for DwGdma {
    fn read(&mut self, off: u32) -> u32 {
        match off {
            DMAC_INTSTATUS => (0..GDMA_CHANNELS).fold(0, |a, n| a | ((self.r(Self::ch(n, CH_INTSTATUS)) != 0) as u32) << n),
            DMAC_RESET => 0,
            _ if off < 0x1000 => self.r(off),
            _ => 0,
        }
    }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect {
        match off {
            DMAC_CHEN0 => {
                // CH_EN with its write enable in bits 8..: a channel starts when it is enabled
                let we = (v >> 8) & 0xf;
                let old = self.r(DMAC_CHEN0);
                let new = (old & !we) | (v & we);
                for n in 0..GDMA_CHANNELS { if new & !old & 1 << n != 0 { self.busy[n] = Some(self.frame_cycles); } if new & 1 << n == 0 { self.busy[n] = None; } }
                self.regs[(DMAC_CHEN0 / 4) as usize] = new;
            }
            DMAC_RESET => { if v & 1 != 0 { self.regs.iter_mut().for_each(|r| *r = 0); self.busy = [None; GDMA_CHANNELS]; } }
            _ if off >= 0x100 && off & 0xff == CH_INTCLEAR => { let i = ((off & !0xff) + CH_INTSTATUS) / 4; self.regs[i as usize] &= !v; }
            _ if off < 0x1000 => self.regs[(off / 4) as usize] = v,
            _ => {}
        }
        WriteEffect::NONE
    }
    fn irq_sources(&self) -> u64 { self.irq() as u64 }
}

// ---------------------------------------------------------------- 2D-DMA

pub const DMA2D_TX: usize = 3;
pub const DMA2D_RX: usize = 2;
const OUT_INT_RAW: u32 = 0x04; const OUT_INT_ENA: u32 = 0x08; const OUT_INT_ST: u32 = 0x0c; const OUT_INT_CLR: u32 = 0x10;
const OUT_LINK_CONF: u32 = 0x1c; const OUT_LINK_ADDR: u32 = 0x20; const OUT_PERI_SEL: u32 = 0x38;
const IN_BASE: u32 = 0x500;
const IN_LINK_CONF: u32 = 0x1c; const IN_LINK_ADDR: u32 = 0x20; const IN_PERI_SEL: u32 = 0x3c;
const OUTLINK_START: u32 = 1 << 21; const INLINK_START: u32 = 1 << 22;
// interrupt bits: done 0, eof 1 (in: suc_eof), total eof 3 (out)
const INT_DONE: u32 = 1; const INT_EOF: u32 = 2; const OUT_TOTAL_EOF: u32 = 8;

/// A 2D-DMA descriptor (`dma2d_descriptor_t`, 24 bytes).
#[derive(Clone, Copy, Debug)]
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
    fn bpp2(&self) -> usize { [1, 2, 3, 4, 6, 8].get(((self.w1 >> 28) & 0xf) as usize).copied().unwrap_or(2) }
    /// The (x, y, w, h) block in a picture `ha` × `va`, or a 1D buffer of `len` bytes.
    fn block(&self) -> (usize, usize, usize, usize, usize, usize) {
        let (vb, hb) = ((self.w0 & 0x3fff) as usize, ((self.w0 >> 14) & 0x3fff) as usize);
        let (va, ha) = ((self.w1 & 0x3fff) as usize, ((self.w1 >> 14) & 0x3fff) as usize);
        let (y, x) = ((self.w2 & 0x3fff) as usize, ((self.w2 >> 14) & 0x3fff) as usize);
        (x, y, hb, vb, ha, va)
    }
}

pub struct Dma2d { regs: Vec<u32>, debug: bool }

impl Default for Dma2d { fn default() -> Self { Self::new() } }

impl Dma2d {
    pub fn new() -> Self { Dma2d { regs: vec![0; 0x400], debug: false } }
    fn r(&self, off: u32) -> u32 { self.regs[(off / 4) as usize] }
    fn out(ch: usize, off: u32) -> u32 { 0x100 * ch as u32 + off }
    fn inn(ch: usize, off: u32) -> u32 { IN_BASE + 0x100 * ch as u32 + off }
    /// Asserted sources, in the order: IN ch0, IN ch1, OUT ch0, OUT ch1, OUT ch2.
    pub fn irq_bits(&self) -> u64 {
        let st = |o: u32| self.r(o) & self.r(o + 4) != 0; // raw at +4, ena at +8: raw & ena
        let ins = |c: usize| { let b = Self::inn(c, OUT_INT_RAW); self.r(b) & self.r(b + 4) != 0 };
        let outs = |c: usize| st(Self::out(c, OUT_INT_RAW));
        (ins(0) as u64) | (ins(1) as u64) << 1 | (outs(0) as u64) << 2 | (outs(1) as u64) << 3 | (outs(2) as u64) << 4
    }
    /// A memory-to-memory copy, when an RX channel and the TX channel it pairs with (both on the
    /// same M2M trigger, `PERI_SEL`) have been started.
    pub fn run(&mut self, mem: &mut dyn DmaMemory) {
        for rx in 0..DMA2D_RX {
            if self.r(Self::inn(rx, IN_LINK_CONF)) & INLINK_START == 0 { continue; }
            let sel = self.r(Self::inn(rx, IN_PERI_SEL)) & 7;
            let Some(tx) = (0..DMA2D_TX).find(|&t| self.r(Self::out(t, OUT_LINK_CONF)) & OUTLINK_START != 0 && self.r(Self::out(t, OUT_PERI_SEL)) & 7 == sel) else { continue };
            self.regs[(Self::inn(rx, IN_LINK_CONF) / 4) as usize] &= !INLINK_START;
            self.regs[(Self::out(tx, OUT_LINK_CONF) / 4) as usize] &= !OUTLINK_START;
            // gather the source pixels, block by block
            let mut data = Vec::new();
            let mut a = self.r(Self::out(tx, OUT_LINK_ADDR));
            while let Some(d) = Desc2d::read(mem, a) {
                data.extend(Self::read_block(&d, mem));
                if d.eof() { break; }
                a = d.next;
            }
            // and spread them over the destination blocks
            let mut pos = 0;
            let mut a = self.r(Self::inn(rx, IN_LINK_ADDR));
            while let Some(d) = Desc2d::read(mem, a) {
                pos += Self::write_block(&d, mem, &data[pos.min(data.len())..]);
                // the receive side's descriptors go back to the CPU
                mem.write(a, &(d.w0 & !(1 << 31)).to_le_bytes());
                if d.eof() || pos >= data.len() { break; }
                a = d.next;
            }
            if self.debug { eprintln!("[dma2d] tx{} -> rx{}: {} bytes", tx, rx, data.len()); }
            self.regs[(Self::out(tx, OUT_INT_RAW) / 4) as usize] |= INT_DONE | INT_EOF | OUT_TOTAL_EOF;
            self.regs[(Self::inn(rx, OUT_INT_RAW) / 4) as usize] |= INT_DONE | INT_EOF;
        }
    }
    fn rows(d: &Desc2d) -> Vec<(u32, usize)> {
        let (x, y, hb, vb, ha, _va) = d.block();
        let b2 = d.bpp2();
        if !d.two_d() { return vec![(d.buf, hb | ha << 14)]; }
        (0..vb).map(|r| (d.buf + (((y + r) * ha + x) * b2 / 2) as u32, hb * b2 / 2)).collect()
    }
    fn read_block(d: &Desc2d, mem: &mut dyn DmaMemory) -> Vec<u8> {
        let mut out = Vec::new();
        for (a, n) in Self::rows(d) { let mut b = vec![0; n]; mem.read(a, &mut b); out.extend(b); }
        out
    }
    fn write_block(d: &Desc2d, mem: &mut dyn DmaMemory, data: &[u8]) -> usize {
        let mut pos = 0;
        for (a, n) in Self::rows(d) {
            let n = n.min(data.len() - pos);
            mem.write(a, &data[pos..pos + n]);
            pos += n;
            if pos >= data.len() { break; }
        }
        pos
    }
    pub fn pending(&self) -> bool {
        (0..DMA2D_RX).any(|c| self.r(Self::inn(c, IN_LINK_CONF)) & INLINK_START != 0)
    }
}

impl Device for Dma2d {
    fn read(&mut self, off: u32) -> u32 {
        // INT_ST = RAW & ENA, for OUT channels at 0x0c, IN channels at 0x50c
        if off < 0x1000 && off & 0xff == OUT_INT_ST && (off < 0x300 || (IN_BASE..IN_BASE + 0x300).contains(&off)) {
            return self.r(off - 8) & self.r(off - 4);
        }
        // OUT_STATE (0x24) and IN_STATE (0x524) of each channel: RESET_AVAIL (bit 24 out, bit 23
        // in; reset value 1, `register/hw_ver1/soc/dma2d_reg.h`) says the channel may be reset
        // safely, which ESP-IDF waits for before it resets one. Transfers end at once here, so a
        // channel is always idle.
        if off < 0x300 && off & 0xff == 0x24 { return self.r(off) | 1 << 24; }
        if (IN_BASE..IN_BASE + 0x300).contains(&off) && off & 0xff == 0x24 { return self.r(off) | 1 << 23; }
        if off < 0x1000 { self.r(off) } else { 0 }
    }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect {
        if off < 0x1000 && off & 0xff == OUT_INT_CLR && (off < 0x300 || (IN_BASE..IN_BASE + 0x300).contains(&off)) {
            self.regs[((off - 0xc) / 4) as usize] &= !v;
        } else if off < 0x1000 {
            self.regs[(off / 4) as usize] = v;
        }
        let _ = OUT_INT_ENA;
        WriteEffect::NONE
    }
    fn irq_sources(&self) -> u64 { self.irq_bits() }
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
    #[test]
    fn channels_may_always_be_reset() {
        let mut d = Dma2d::new();
        assert_eq!(d.read(0x24) & 1 << 24, 1 << 24);
        assert_eq!(d.read(0x124) & 1 << 24, 1 << 24);
        assert_eq!(d.read(IN_BASE + 0x24) & 1 << 23, 1 << 23);
    }
    fn put(m: &mut Ram, a: usize, words: &[u32]) { for (i, w) in words.iter().enumerate() { m.0[a + 4 * i..a + 4 * i + 4].copy_from_slice(&w.to_le_bytes()); } }

    #[test]
    fn a_long_dcs_write_becomes_one_packet_and_the_phy_locks() {
        let mut d = Dsi::new();
        assert_eq!(d.read(PHY_STATUS), 0);
        d.write(PHY_RSTZ, 0xf);
        assert_eq!(d.read(PHY_STATUS) & 0x95, 0x95, "locked, clock and data lanes stopped");
        d.write(GEN_PLD_DATA, u32::from_le_bytes([0xb2, 0x10, 0, 0]));
        d.write(GEN_HDR, 0x39 | 2 << 8);
        assert_eq!(d.out.take(), Some((0x39, vec![0xb2, 0x10])));
    }

    #[test]
    fn a_frame_and_a_block_copy_move_through_memory() {
        let mut m = Ram(vec![0; 0x4000]);
        // DW_GDMA: one LLI (valid, last, interrupt) of 8 × 4-byte items at 0x1000
        put(&mut m, 0x100, &[0x1000, 0, 0, 0, 7, 0, 0, 0, 2 << 8, 1 << 31 | 1 << 30 | 1 << 26]);
        for i in 0..32 { m.0[0x1000 + i] = i as u8; }
        let mut g = DwGdma::new(600);
        g.write(DMAC_CFG, 3);
        g.write(DwGdma::ch(0, CH_LLP), 0x100);
        g.write(DwGdma::ch(0, CH_INTSTATUS_ENABLE), 3); g.write(DwGdma::ch(0, CH_INTSIGNAL_ENABLE), 3);
        g.write(DMAC_CHEN0, 0x101);
        assert!(g.advance(5, &mut m).is_none(), "a frame takes its time");
        let f = g.advance(10, &mut m).unwrap();
        assert_eq!((f.len(), f[31]), (32, 31));
        assert!(g.irq());
        assert_eq!(g.read(DMAC_CHEN0) & 1, 0);
        // 2D-DMA: copy a 2 × 2 block of 2-byte pixels from (1, 1) of a 4 × 4 picture to (0, 0)
        let (pb2, two_d) = (3u32 << 28, 1u32 << 29);
        let desc = |vb: u32, hb: u32, va: u32, ha: u32, y: u32, x: u32, buf: u32| [vb | hb << 14 | two_d | 1 << 30 | 1 << 31, va | ha << 14 | pb2, y | x << 14, buf, 0];
        put(&mut m, 0x200, &desc(2, 2, 4, 4, 1, 1, 0x2000));
        put(&mut m, 0x300, &desc(2, 2, 4, 4, 0, 0, 0x3000));
        for i in 0..32 { m.0[0x2000 + i] = 100 + i as u8; }
        let mut d = Dma2d::new();
        d.write(Dma2d::out(0, OUT_LINK_ADDR), 0x200); d.write(Dma2d::inn(0, IN_LINK_ADDR), 0x300);
        d.write(Dma2d::inn(0, OUT_INT_ENA), INT_EOF);
        d.write(Dma2d::out(0, OUT_LINK_CONF), OUTLINK_START); d.write(Dma2d::inn(0, IN_LINK_CONF), INLINK_START);
        assert!(d.pending());
        d.run(&mut m);
        // row 1 of the source starts at byte 8, x = 1 adds 2 bytes
        assert_eq!(&m.0[0x3000..0x3004], &[110, 111, 112, 113]);
        assert_eq!(&m.0[0x3008..0x300c], &[118, 119, 120, 121]);
        assert_eq!(d.irq_bits() & 1, 1, "RX channel 0's EOF");
    }
}
