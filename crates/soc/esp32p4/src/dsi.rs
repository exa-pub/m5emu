//! The ESP32-P4's display path: the MIPI-DSI host (Synopsys DesignWare DSI host at 0x500A_0000)
//! with Espressif's bridge (0x500A_0800), the DW_GDMA AXI DMA controller (0x5008_1000) that
//! feeds the bridge one frame at a time, and the 2D-DMA (0x5008_8000) that copies drawn areas into
//! the frame buffer.
//!
//! Sources: `register/hw_ver3/soc/mipi_dsi_host_struct.h`, `mipi_dsi_bridge_reg.h`,
//! `dw_gdma_reg.h`, `reg_base.h` and `ld/esp32p4.peripherals.ld` (ESP-IDF 2ef4b3a9); how ESP-IDF
//! drives them: `mipi_dsi_hal.c`, `mipi_dsi_brg_ll.h`, `esp_lcd_mipi_dsi_bus.c`,
//! `esp_lcd_panel_dpi.c`, `dw_gdma.c`; a channel's abort: `dw_gdma_ll_channel_abort` in
//! <https://github.com/espressif/esp-idf/blob/v5.5.6/components/hal/esp32p4/include/hal/dw_gdma_ll.h>.
//!
//! What the model does: the D-PHY locks and its lanes stop as soon as it is powered; packets
//! written through the generic interface (`GEN_HDR`, `GEN_PLD_DATA`) go to the panel as DSI
//! packets, and a read packet's answer comes back through the read FIFO. A DW_GDMA channel that
//! is enabled walks its linked list and hands the frame to the panel a frame time (60 Hz) later,
//! with the block-done interrupts the driver re-arms the list on. The bridge's input format
//! (`PIXEL_TYPE` 0x818 `RAW_TYPE`: 0 RGB888, 1 RGB666, 2 RGB565, 9 YUV422, 12 gray) says how
//! the frame's bytes are pixels. Guesses: transfers take no bus time; an abort ends at
//! once; the frame period does not follow the configured pixel clock.

use esp_periph::sdmmc::DmaMemory;
use esp_periph::{Device, WriteEffect};
use std::collections::VecDeque;

// ---------------------------------------------------------------- DSI host and bridge

const GEN_HDR: u32 = 0x6c; const GEN_PLD_DATA: u32 = 0x70; const CMD_PKT_STATUS: u32 = 0x74;
const PHY_RSTZ: u32 = 0xa0; const PHY_STATUS: u32 = 0xb0; const INT_ST0: u32 = 0xbc; const INT_ST1: u32 = 0xc0;
const VID_PKT_SIZE: u32 = 0x3c; const VID_VACTIVE_LINES: u32 = 0x60;
const BRG_DPI_CONFIG_UPDATE: u32 = 0x844; const BRG_PIXEL_TYPE: u32 = 0x818;

/// How the bridge reads the frame buffer's bytes.
#[derive(Clone, Copy, Debug, PartialEq, emu_snap::Snap)]
pub enum PixelFormat { Rgb565, Rgb666, Rgb888, Yuv422, Gray8 }
impl PixelFormat {
    /// Bytes per pixel × 2.
    pub fn bytes2(self) -> usize { match self { PixelFormat::Rgb565 | PixelFormat::Yuv422 => 4, PixelFormat::Gray8 => 2, _ => 6 } }
    /// A frame of `w` × `h` of these pixels as RGB565, little-endian. RGB888 is stored blue first
    /// (`lv_color_t` and the 2D-DMA's conversions), RGB666 as RGB888 with the low bits unused; YUV422
    /// is Y0 U Y1 V (BT.601, limited range).
    pub fn to_rgb565(self, frame: &[u8], w: usize, h: usize) -> Option<Vec<u8>> {
        let n = w * h;
        if frame.len() < n * self.bytes2() / 2 { return None; }
        let pack = |r: u32, g: u32, b: u32| (((r >> 3) << 11 | (g >> 2) << 5 | b >> 3) as u16).to_le_bytes();
        Some(match self {
            PixelFormat::Rgb565 => frame[..n * 2].to_vec(),
            PixelFormat::Rgb888 | PixelFormat::Rgb666 => frame[..n * 3].chunks_exact(3).flat_map(|p| pack(p[2] as u32, p[1] as u32, p[0] as u32)).collect(),
            PixelFormat::Gray8 => frame[..n].iter().flat_map(|&g| pack(g as u32, g as u32, g as u32)).collect(),
            PixelFormat::Yuv422 => frame[..n * 2].chunks_exact(4).flat_map(|q| {
                let px = |y: u8| {
                    let (c, d, e) = (y as i32 - 16, q[1] as i32 - 128, q[3] as i32 - 128);
                    let cl = |v: i32| (v >> 8).clamp(0, 255) as u32;
                    pack(cl(298 * c + 409 * e + 128), cl(298 * c - 100 * d - 208 * e + 128), cl(298 * c + 516 * d + 128))
                };
                let (a, b) = (px(q[0]), px(q[2]));
                [a[0], a[1], b[0], b[1]]
            }).collect(),
        })
    }
}

/// A packet on the link, for the board: (data type, payload; for short packets the two
/// parameter bytes, for long ones the payload).
pub type DsiPacket = (u8, Vec<u8>);

#[derive(emu_snap::Snap)]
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
    /// The bridge's input pixels (`PIXEL_TYPE.RAW_TYPE`, `mipi_dsi_brg_ll_set_input_color_format`).
    pub fn pixel_format(&self) -> PixelFormat {
        match self.r(BRG_PIXEL_TYPE) & 0xf { 0 => PixelFormat::Rgb888, 1 => PixelFormat::Rgb666, 9 => PixelFormat::Yuv422, 12 => PixelFormat::Gray8, _ => PixelFormat::Rgb565 }
    }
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
            PHY_RSTZ | VID_PKT_SIZE | VID_VACTIVE_LINES | BRG_PIXEL_TYPE => self.r(off),
            _ if off < 0x1000 => { esp_periph::mmio::unmodelled(); self.r(off) }
            _ => { esp_periph::mmio::unmodelled(); 0 }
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
            PHY_RSTZ | VID_PKT_SIZE | VID_VACTIVE_LINES | BRG_PIXEL_TYPE | BRG_DPI_CONFIG_UPDATE => self.regs[(off / 4) as usize] = v,
            _ if off < 0x1000 => { esp_periph::mmio::unmodelled(); self.regs[(off / 4) as usize] = v }
            _ => esp_periph::mmio::unmodelled(),
        }
        WriteEffect::NONE
    }
    fn debug(&mut self, on: bool) { self.debug = on; }
}

// ---------------------------------------------------------------- DW_GDMA

const DMAC_CFG: u32 = 0x10; const DMAC_CHEN0: u32 = 0x18; const DMAC_CHEN1: u32 = 0x1c; const DMAC_INTSTATUS: u32 = 0x30;
const DMAC_RESET: u32 = 0x58;
const CH_SAR: u32 = 0x00; const CH_DAR: u32 = 0x08; const CH_BLOCK_TS: u32 = 0x10; const CH_CTL: u32 = 0x18; const CH_CFG: u32 = 0x20;
const CH_LLP: u32 = 0x28; const CH_INTSTATUS_ENABLE: u32 = 0x80; const CH_INTSTATUS: u32 = 0x88;
const CH_INTSIGNAL_ENABLE: u32 = 0x90; const CH_INTCLEAR: u32 = 0x98;
const BLOCK_TFR_DONE: u32 = 1; const DMA_TFR_DONE: u32 = 2;
const CH_ABORTED: u32 = 1 << 31;
pub const GDMA_CHANNELS: usize = 4;

#[derive(emu_snap::Snap)]
pub struct DwGdma {
    regs: Vec<u32>,
    /// CPU cycles left until each enabled channel's transfer completes
    busy: [Option<u64>; GDMA_CHANNELS],
    pub frame_cycles: u64,
    /// a camera frame's time: a channel that reads the CSI bridge completes once a frame has come
    pub camera_frame_cycles: u64,
}

/// A transfer the controller finished.
#[derive(emu_snap::Snap)]
pub enum Done {
    /// a linked list walked: the bytes it read (a frame for the DSI bridge)
    Frame(Vec<u8>),
    /// channel `ch` (contiguous, from the CSI bridge's window) is due to receive a frame at `dar`,
    /// at most `max` bytes; the bus fills it and calls `csi_done`
    Csi { ch: usize, dar: u32, max: usize },
}

impl DwGdma {
    pub fn new(cpu_hz: u64) -> Self { DwGdma { regs: vec![0; 0x400], busy: [None; GDMA_CHANNELS], frame_cycles: cpu_hz / 60, camera_frame_cycles: cpu_hz / 30 } }
    /// Channel `n` reads from the CSI bridge in a single contiguous block (`CFG.SRC_MULTBLK_TYPE` 0).
    fn from_csi(&self, n: usize) -> bool { self.r(Self::ch(n, CH_CFG)) & 3 == 0 && self.r(Self::ch(n, CH_SAR)) == crate::csi::CSI_BRIDGE_MEM }
    fn r(&self, off: u32) -> u32 { self.regs[(off / 4) as usize] }
    fn ch(n: usize, off: u32) -> u32 { 0x100 * (n as u32 + 1) + off }
    /// A channel register the model uses.
    fn ch_used(off: u32) -> bool {
        (0x100..0x100 * (GDMA_CHANNELS as u32 + 1)).contains(&off)
            && matches!(off & 0xff, CH_SAR | CH_DAR | CH_BLOCK_TS | CH_CTL | CH_CFG | CH_LLP | CH_INTSTATUS_ENABLE | CH_INTSTATUS | CH_INTSIGNAL_ENABLE)
    }
    pub fn irq(&self) -> bool {
        self.r(DMAC_CFG) & 2 != 0 && (0..GDMA_CHANNELS).any(|n| self.r(Self::ch(n, CH_INTSTATUS)) & self.r(Self::ch(n, CH_INTSIGNAL_ENABLE)) != 0)
    }
    /// Let `cycles` pass; a channel whose transfer is due walks its linked list, or (from the
    /// CSI bridge) asks for a camera frame. Returns what finished.
    pub fn advance(&mut self, cycles: u64, mem: &mut dyn DmaMemory) -> Vec<Done> {
        let mut done = Vec::new();
        for n in 0..GDMA_CHANNELS {
            let Some(left) = self.busy[n] else { continue };
            if left > cycles { self.busy[n] = Some(left - cycles); continue; }
            self.busy[n] = None;
            if self.from_csi(n) {
                // BLOCK_TS + 1 items of the CTL's source width
                let width = 1usize << ((self.r(Self::ch(n, CH_CTL)) >> 8) & 7);
                done.push(Done::Csi { ch: n, dar: self.r(Self::ch(n, CH_DAR)), max: (self.r(Self::ch(n, CH_BLOCK_TS)) as usize + 1) * width });
            } else {
                done.push(Done::Frame(self.transfer(n, mem)));
            }
        }
        done
    }
    /// The CSI channel `n` got no frame: it waits for the next one.
    pub fn retry(&mut self, n: usize) { if self.r(DMAC_CHEN0) & 1 << n != 0 { self.busy[n] = Some(self.camera_frame_cycles); } }
    /// The CSI channel `n` received its frame: the block and the transfer are done.
    pub fn csi_done(&mut self, n: usize) {
        let i = (Self::ch(n, CH_INTSTATUS) / 4) as usize;
        self.regs[i] |= (BLOCK_TFR_DONE | DMA_TFR_DONE) & self.r(Self::ch(n, CH_INTSTATUS_ENABLE));
        self.regs[(DMAC_CHEN0 / 4) as usize] &= !(1 << n);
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
            // CHn_ABORT clears itself once the channel has stopped: here at once
            DMAC_CHEN1 => 0,
            DMAC_CFG | DMAC_CHEN0 => self.r(off),
            _ if Self::ch_used(off) => self.r(off),
            _ if off < 0x1000 => { esp_periph::mmio::unmodelled(); self.r(off) }
            _ => { esp_periph::mmio::unmodelled(); 0 }
        }
    }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect {
        match off {
            DMAC_CHEN0 => {
                // CH_EN with its write enable in bits 8..: a channel starts when it is enabled
                let we = (v >> 8) & 0xf;
                let old = self.r(DMAC_CHEN0);
                let new = (old & !we) | (v & we);
                for n in 0..GDMA_CHANNELS {
                    if new & !old & 1 << n != 0 { self.busy[n] = Some(if self.from_csi(n) { self.camera_frame_cycles } else { self.frame_cycles }); }
                    if new & 1 << n == 0 { self.busy[n] = None; }
                }
                self.regs[(DMAC_CHEN0 / 4) as usize] = new;
            }
            DMAC_CHEN1 => {
                // CHn_ABORT with its write enable in bits 8..: an enabled channel stops where it is
                for n in 0..GDMA_CHANNELS {
                    if v & v >> 8 & 1 << n == 0 || self.r(DMAC_CHEN0) & 1 << n == 0 { continue; }
                    self.busy[n] = None;
                    self.regs[(DMAC_CHEN0 / 4) as usize] &= !(1 << n);
                    self.regs[(Self::ch(n, CH_INTSTATUS) / 4) as usize] |= CH_ABORTED & self.r(Self::ch(n, CH_INTSTATUS_ENABLE));
                }
            }
            DMAC_RESET => { if v & 1 != 0 { self.regs.iter_mut().for_each(|r| *r = 0); self.busy = [None; GDMA_CHANNELS]; } }
            _ if off >= 0x100 && off & 0xff == CH_INTCLEAR => { let i = ((off & !0xff) + CH_INTSTATUS) / 4; self.regs[i as usize] &= !v; }
            DMAC_CFG => self.regs[(off / 4) as usize] = v,
            _ if Self::ch_used(off) => self.regs[(off / 4) as usize] = v,
            _ if off < 0x1000 => { esp_periph::mmio::unmodelled(); self.regs[(off / 4) as usize] = v }
            _ => esp_periph::mmio::unmodelled(),
        }
        WriteEffect::NONE
    }
    fn irq_sources(&self) -> u64 { self.irq() as u64 }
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
    fn a_frame_moves_through_memory() {
        let mut m = Ram(vec![0; 0x4000]);
        // DW_GDMA: one LLI (valid, last, interrupt) of 8 × 4-byte items at 0x1000
        put(&mut m, 0x100, &[0x1000, 0, 0, 0, 7, 0, 0, 0, 2 << 8, 1 << 31 | 1 << 30 | 1 << 26]);
        for i in 0..32 { m.0[0x1000 + i] = i as u8; }
        let mut g = DwGdma::new(600);
        g.write(DMAC_CFG, 3);
        g.write(DwGdma::ch(0, CH_CFG), 3 | 3 << 2);
        g.write(DwGdma::ch(0, CH_LLP), 0x100);
        g.write(DwGdma::ch(0, CH_INTSTATUS_ENABLE), 3); g.write(DwGdma::ch(0, CH_INTSIGNAL_ENABLE), 3);
        g.write(DMAC_CHEN0, 0x101);
        assert!(g.advance(5, &mut m).is_empty(), "a frame takes its time");
        let Some(Done::Frame(f)) = g.advance(10, &mut m).pop() else { panic!("no frame") };
        assert_eq!((f.len(), f[31]), (32, 31));
        assert!(g.irq());
        assert_eq!(g.read(DMAC_CHEN0) & 1, 0);
    }
    /// ESP-IDF's `esp_restart` aborts every channel, whether it runs or not, and waits for the bit.
    #[test]
    fn an_abort_stops_the_channel_and_clears_itself() {
        let mut m = Ram(vec![0; 0x200]);
        let mut g = DwGdma::new(600);
        g.write(DwGdma::ch(1, CH_CFG), 3 | 3 << 2);
        g.write(DwGdma::ch(1, CH_INTSTATUS_ENABLE), CH_ABORTED);
        g.write(DMAC_CHEN0, 0x202);
        for n in 0..GDMA_CHANNELS {
            g.write(DMAC_CHEN1, 0x101 << n);
            assert_eq!(g.read(DMAC_CHEN1) & 0x101 << n, 0, "channel {n}");
        }
        assert_eq!(g.read(DMAC_CHEN0) & 2, 0);
        assert!(g.advance(1000, &mut m).is_empty(), "the frame is not finished");
        assert_eq!((g.read(DwGdma::ch(0, CH_INTSTATUS)), g.read(DwGdma::ch(1, CH_INTSTATUS))), (0, CH_ABORTED));
    }
}
