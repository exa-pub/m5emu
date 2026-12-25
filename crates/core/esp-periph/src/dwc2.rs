//! Synopsys DesignWare USB 2.0 OTG controller ("DWC2", "OTG_FS") in device mode, as Espressif
//! integrates it in the ESP32-S2 and ESP32-S3: full speed through the FS PHY, seven endpoints
//! (EP0 and six more), at most five IN endpoints active (each with its dedicated TX FIFO), one
//! shared RX FIFO, slave mode (the CPU moves every word through the FIFO windows).
//!
//! Espressif's TRM documents the controller's behaviour but not its registers (ESP32-S3 TRM v1.8
//! §32.5: "subject to a Non-Disclosure Agreement"). The register layout and bit fields here come
//! from the code that drives the chip:
//! - ESP-IDF v5.5.5 `components/soc/esp32s3/include/soc/usb_dwc_struct.h` and `usb_dwc_cfg.h`
//!   <https://github.com/espressif/esp-idf/blob/b774170ff46c393eeb5e495ea37936038d3f4f4f/components/soc/esp32s3/include/soc/usb_dwc_struct.h>
//! - TinyUSB's DWC2 port as MicroPython v1.27 pins it (`dwc2_type.h`, `dcd_dwc2.c`,
//!   `dwc2_common.c`, and `dwc2_info.py` with the identification registers read off an ESP32-S3)
//!   <https://github.com/micropython/tinyusb-espressif/tree/e4c0ec3caab3d9c25374de7047653b9ced8f14ff/src/portable/synopsys/dwc2>
//!
//! What the controller does with a transaction follows the TRM (§32.3.2.2 FIFO access, §32.3.4
//! interrupt hierarchy, table 32.3-1 slave-mode transactions) and the order of events TinyUSB's
//! slave-mode and buffer-DMA drivers rely on. Buffer DMA (GAHBCFG.DMAEn, §32.3.5.2) moves the same
//! FIFO contents to and from memory: the SoC asks `dma_next` for the next memory operation and
//! carries it out. An isochronous IN endpoint sends in the frames of the parity it was armed for;
//! the incomplete-isochronous interrupts (GINTSTS.IISOIXFR, INCOMPISOOUT) are never raised.
//! Device-mode scatter/gather DMA is not modelled. Host mode, with the scatter/gather DMA it
//! uses, is in `host.rs`.
//!
//! Guesses, the registers being undocumented (the code marks each): a SETUP makes EP0 NAK in both
//! directions until software re-arms it, a core soft reset keeps only GUSBCFG, the FIFO size
//! registers leave reset at the full 256 words, and an isochronous IN endpoint with nothing to
//! send in a frame answers with a zero-length packet.
use crate::device::{Device, WriteEffect};
use crate::regram::RegRam;
use crate::usb::{Handshake, UsbPort};
use std::collections::VecDeque;

mod host;
pub use host::{DmaMem, HostPort};

/// Endpoints including EP0 (GHWCFG2.NumDevEps + 1; usb_dwc_cfg.h OTG_NUM_EPS = 6).
pub const ENDPOINTS: usize = 7;
/// Words of FIFO RAM (TRM §32.3.3: "a depth of 256").
pub const FIFO_WORDS: u32 = 256;

// identification, read off an ESP32-S3 (dwc2_info.py 'ESP32-S2/S3'): core v4.00a, internal DMA,
// FS PHY, 7 device endpoints (GHWCFG2), dynamic FIFO 200 words deep (GHWCFG3), dedicated TX
// FIFOs, 5 IN endpoints (GHWCFG4)
/// GSNPSID and GHWCFG1..4.
const IDS: [u32; 5] = [0x4F54_400A, 0, 0x224D_D930, 0x00C8_04B5, 0xD3F0_A030];

// GINTSTS (dwc2_type.h GINTSTS_*_Pos)
const CURMOD: u32 = 1 << 0;
const OTGINT: u32 = 1 << 2;
const SOF: u32 = 1 << 3;
const RXFLVL: u32 = 1 << 4;
const GINAKEFF: u32 = 1 << 6;
const GOUTNAKEFF: u32 = 1 << 7;
const ESUSP: u32 = 1 << 10;
const USBSUSP: u32 = 1 << 11;
const USBRST: u32 = 1 << 12;
const ENUMDNE: u32 = 1 << 13;
const IEPINT: u32 = 1 << 18;
const OEPINT: u32 = 1 << 19;
const WKUINT: u32 = 1 << 31;
// host mode (usb_dwc_ll.h USB_DWC_LL_INTR_CORE_*): PrtInt and HChInt mirror HPRT and HAINT
const PRTINT: u32 = 1 << 24;
const HCHINT: u32 = 1 << 25;
const DISCONNINT: u32 = 1 << 29;
/// The GINTSTS bits that latch an event and are cleared by writing 1: MMIS, SOF, ESUSP, USBSUSP,
/// USBRST, ENUMDNE, ISOODRP, EOPF, IISOIXFR, INCOMPISOOUT, RSTDET, CIDSCHG, DISCINT, SRQINT, WKUINT.
/// The others (RXFLVL, the NAK-effective bits, IEPINT, OEPINT, OTGINT) mirror state.
const GINTSTS_W1C: u32 = (1 << 1) | SOF | ESUSP | USBSUSP | USBRST | ENUMDNE | (1 << 14) | (1 << 15)
    | (1 << 20) | (1 << 21) | (1 << 23) | (1 << 28) | (1 << 29) | (1 << 30) | WKUINT;

// GRSTCTL
const CSRST: u32 = 1 << 0;
const RXFFLSH: u32 = 1 << 4;
const TXFFLSH: u32 = 1 << 5;
const AHBIDL: u32 = 1 << 31;

// DCTL
const SDIS: u32 = 1 << 1;
const SGINAK: u32 = 1 << 7;
const CGINAK: u32 = 1 << 8;
const SGONAK: u32 = 1 << 9;
const CGONAK: u32 = 1 << 10;

// D{IE,OE}PCTL
const USBAEP: u32 = 1 << 15;
/// DPID, or for an isochronous endpoint EONum: the frame parity its packet goes out in
/// (Linux dwc2 hw.h DXEPCTL_DPID / DXEPCTL_EOFRNUM)
const EONUM: u32 = 1 << 16;
const NAKSTS: u32 = 1 << 17;
const STALL: u32 = 1 << 21;
const CNAK: u32 = 1 << 26;
const SNAK: u32 = 1 << 27;
/// SetD0PID / SetEvenFr and SetD1PID / SetOddFr (hw.h DXEPCTL_SETD0PID, DXEPCTL_SETODDFR)
const SEVNFRM: u32 = 1 << 28;
const SODDFRM: u32 = 1 << 29;
const EPDIS: u32 = 1 << 30;
const EPENA: u32 = 1 << 31;
/// What software can write and read back: MPS, USBAEP, EPTYP, SNPM, STALL, TXFNUM.
const EPCTL_STORED: u32 = 0x7ff | USBAEP | (3 << 18) | (1 << 20) | STALL | (0xf << 22);

// D{IE,OE}PINT
const XFRC: u32 = 1 << 0;
const EPDISD: u32 = 1 << 1;
const SETUP_DONE_INT: u32 = 1 << 3; // DOEPINT.STUP
const ITTXFE: u32 = 1 << 4;        // DIEPINT: IN token with the TX FIFO empty
const INEPNE: u32 = 1 << 6;        // DIEPINT: IN endpoint NAK effective
const TXFE: u32 = 1 << 7;          // DIEPINT: TX FIFO empty (read-only, follows the FIFO)
const AHBERR: u32 = 1 << 2;        // D{IE,OE}PINT: the DMA's bus access failed
const STPKTRX: u32 = 1 << 15;      // DOEPINT: a SETUP packet went to memory (buffer DMA)
// GAHBCFG
const DMAEN: u32 = 1 << 5;

// GRXSTSP packet status (dwc2_type.h GRXSTS_PKTSTS_*)
const PKT_OUT_DATA: u32 = 2;
const PKT_OUT_DONE: u32 = 3;
const PKT_SETUP_DONE: u32 = 4;
const PKT_SETUP_DATA: u32 = 6;

/// DSTS.EnumSpd for full speed on the dedicated FS PHY at 48 MHz (dwc2_type.h DCFG_SPEED_FULL_48MHZ).
const SPEED_FS_48MHZ: u32 = 3;

#[derive(Clone, Default, emu_snap::Snap)]
struct InEp { ctl: u32, int: u32, tsiz: u32, dma: u32, fifo: VecDeque<u32>,
              /// the lengths of the whole packets in the FIFO, in order
              packets: VecDeque<u16>,
              /// bytes written towards the next packet
              partial: u32,
              /// buffer DMA: bytes of the enabled transfer not yet fetched into the FIFO
              dma_left: u32 }

/// A memory access the core's DMA wants made (`Dwc2::dma_next`).
#[derive(Clone, Debug, PartialEq, Eq, emu_snap::Snap)]
pub enum DmaOp {
    /// read `len` bytes at `addr` into the TX FIFO of IN endpoint `ep` (`Dwc2::dma_fetched`)
    Fetch { ep: usize, addr: u32, len: usize },
    /// write `data` at `addr`; `ep` is the OUT endpoint it belongs to, for `Dwc2::dma_failed`
    Store { ep: usize, addr: u32, data: Vec<u8> },
}
#[derive(Clone, Default, emu_snap::Snap)]
struct OutEp { ctl: u32, int: u32, tsiz: u32, dma: u32 }

/// One RX FIFO status entry and the data words behind it.
#[derive(Clone, emu_snap::Snap)]
struct RxEntry { status: u32, data: Vec<u32> }

#[derive(emu_snap::Snap)]
pub struct Dwc2 {
    ids: [u32; 5],
    gotgctl: u32, gotgint: u32, gahbcfg: u32, gusbcfg: u32, gintsts: u32, gintmsk: u32,
    grxfsiz: u32, gnptxfsiz: u32, gdfifocfg: u32, hptxfsiz: u32, dieptxf: [u32; 4],
    dcfg: u32, dctl: u32, diepmsk: u32, doepmsk: u32, daintmsk: u32, diepempmsk: u32, pcgcctl: u32,
    global_in_nak: bool, global_out_nak: bool,
    ep_in: [InEp; ENDPOINTS],
    ep_out: [OutEp; ENDPOINTS],
    rx: VecDeque<RxEntry>,
    /// data words of the entry GRXSTSP popped last, read through any FIFO window
    rx_data: VecDeque<u32>,
    /// a SETUP was received; its "setup stage done" entry follows the next token to EP0
    setup_stage_open: bool,
    frame: u16,
    /// the address the core answers to, and one DCFG.DevAddr holds back until the status stage
    address: u8, address_pending: Option<u8>,
    idle_frames: u32,
    suspended: bool,
    enumerated: bool,
    /// the OTG inputs from the PHY or the GPIO matrix (TRM table 32.4-1)
    pub iddig: bool, pub avalid: bool, pub bvalid: bool,
    /// the root port and the channels in host mode
    pub host: HostPort,
    regs: RegRam,
    pub log: bool,
}

impl Default for Dwc2 { fn default() -> Self { Self::new() } }

impl Dwc2 {
    /// A core that identifies itself with other GSNPSID and GHWCFG1..4. It keeps the S3's endpoints
    /// and FIFO depth.
    pub fn with_ids(ids: [u32; 5]) -> Self { Dwc2 { ids, ..Self::new() } }
    pub fn new() -> Self {
        // FIFO size registers leave reset at the configured depths (usb_dwc_cfg.h: RX 256,
        // non-periodic TX 256 behind it, each dedicated TX FIFO 256): a guess from the databook's
        // convention, which software overwrites before use anyway.
        Dwc2 {
            ids: IDS, gotgctl: 0, gotgint: 0, gahbcfg: 0, gusbcfg: 0, gintsts: 0, gintmsk: 0,
            grxfsiz: FIFO_WORDS, gnptxfsiz: (FIFO_WORDS << 16) | FIFO_WORDS, gdfifocfg: 0, hptxfsiz: 0,
            dieptxf: std::array::from_fn(|i| (FIFO_WORDS << 16) | (FIFO_WORDS * (i as u32 + 2))),
            dcfg: 0, dctl: 0, diepmsk: 0, doepmsk: 0, daintmsk: 0, diepempmsk: 0, pcgcctl: 0,
            global_in_nak: false, global_out_nak: false,
            ep_in: Default::default(), ep_out: Default::default(),
            rx: VecDeque::new(), rx_data: VecDeque::new(), setup_stage_open: false,
            frame: 0, address: 0, address_pending: None, idle_frames: 0, suspended: false, enumerated: false,
            iddig: true, avalid: false, bvalid: false, host: HostPort::default(), regs: RegRam::new(), log: false,
        }
    }

    /// GRSTCTL.CSRST: the core's state machines, FIFOs, endpoint state and interrupts return to
    /// reset. Which configuration registers survive is not documented for this core; here only
    /// GUSBCFG does (TinyUSB writes every other one again after the reset, and rewrites GUSBCFG
    /// from its own copy) — a guess.
    fn soft_reset(&mut self) {
        let (gusbcfg, iddig, avalid, bvalid, log) = (self.gusbcfg, self.iddig, self.avalid, self.bvalid, self.log);
        *self = Dwc2::new();
        self.gusbcfg = gusbcfg; self.iddig = iddig; self.avalid = avalid; self.bvalid = bvalid; self.log = log;
    }

    pub fn host_mode(&self) -> bool {
        // GUSBCFG.ForceHstMode / ForceDevMode, otherwise the ID pin: an A-plug (0) makes a host
        if self.gusbcfg & (1 << 29) != 0 { true } else if self.gusbcfg & (1 << 30) != 0 { false } else { !self.iddig }
    }

    /// The D+ pull-up the core asks the PHY for: device mode, a valid B session, not soft-disconnected.
    pub fn pullup(&self) -> bool { !self.host_mode() && self.bvalid && self.dctl & SDIS == 0 }

    fn ep0_mps(ctl: u32) -> usize { [64, 32, 16, 8][(ctl & 3) as usize] }
    fn mps(n: usize, ctl: u32) -> usize { if n == 0 { Self::ep0_mps(ctl) } else { (ctl & 0x7ff) as usize } }
    /// (transfer size, packet count) fields: EP0 has 7 and 2 (IN) or 1 (OUT) bits, the others 19 and 10.
    fn tsiz_fields(n: usize, out: bool) -> (u32, u32) { if n == 0 { (0x7f, if out { 1 } else { 3 }) } else { (0x7_ffff, 0x3ff) } }
    fn tsiz(n: usize, out: bool, v: u32) -> (u32, u32) { let (xm, pm) = Self::tsiz_fields(n, out); (v & xm, (v >> 19) & pm) }
    fn set_tsiz(n: usize, out: bool, v: &mut u32, size: u32, pkts: u32) {
        let (xm, pm) = Self::tsiz_fields(n, out);
        *v = (*v & !(xm | (pm << 19))) | (size & xm) | ((pkts & pm) << 19);
    }

    /// Depth in words of the TX FIFO an IN endpoint uses (DIEPCTL.TxFNum).
    fn tx_depth(&self, n: usize) -> usize {
        let f = if n == 0 { 0 } else { ((self.ep_in[n].ctl >> 22) & 0xf) as usize };
        let reg = if f == 0 { self.gnptxfsiz } else { self.dieptxf.get(f - 1).copied().unwrap_or(0) };
        (reg >> 16) as usize
    }
    fn tx_free(&self, n: usize) -> usize { self.tx_depth(n).saturating_sub(self.ep_in[n].fifo.len()) }
    fn rx_used(&self) -> usize { self.rx.iter().map(|e| 1 + e.data.len()).sum::<usize>() + self.rx_data.len() }
    fn rx_free(&self) -> usize { ((self.grxfsiz & 0xffff) as usize).saturating_sub(self.rx_used()) }

    /// DIEPINTn as read: the latched events plus TXFE, which follows the FIFO's fill level
    /// (GAHBCFG.TxFELvl: completely empty, or at most half full).
    fn diepint(&self, n: usize) -> u32 {
        let e = &self.ep_in[n];
        let empty = if self.gahbcfg & (1 << 7) != 0 { e.fifo.is_empty() } else { e.fifo.len() * 2 <= self.tx_depth(n) };
        e.int | if empty { TXFE } else { 0 }
    }
    /// DAINT: an endpoint's bit is set while one of its unmasked interrupt bits is (TXFE is
    /// unmasked per endpoint by DIEPEMPMSK).
    fn daint(&self) -> u32 {
        let mut v = 0;
        for n in 0..ENDPOINTS {
            let in_mask = self.diepmsk & !TXFE | if self.diepempmsk & (1 << n) != 0 { TXFE } else { 0 };
            if self.diepint(n) & in_mask != 0 { v |= 1 << n; }
            if self.ep_out[n].int & self.doepmsk != 0 { v |= 1 << (16 + n); }
        }
        v
    }
    fn gintsts(&self) -> u32 {
        let mut v = self.gintsts;
        if self.host_mode() { v |= CURMOD; }
        if self.gotgint != 0 { v |= OTGINT; }
        if !self.rx.is_empty() { v |= RXFLVL; }
        if self.global_in_nak { v |= GINAKEFF; }
        if self.global_out_nak { v |= GOUTNAKEFF; }
        if self.host_mode() {
            if self.host.hprt & host::HPRT_INTS != 0 { v |= PRTINT; }
            if self.host.haint() & self.host.haintmsk != 0 { v |= HCHINT; }
        }
        if self.host.disconnected { v |= DISCONNINT; }
        let daint = self.daint() & self.daintmsk;
        if daint & 0xffff != 0 { v |= IEPINT; }
        if daint >> 16 != 0 { v |= OEPINT; }
        v
    }
    /// The interrupt line (TRM §32.3.4): GAHBCFG.GlblIntrMsk and any unmasked GINTSTS bit.
    pub fn irq(&self) -> bool { self.gahbcfg & 1 != 0 && self.gintsts() & self.gintmsk != 0 }
    pub fn enumerated(&self) -> bool { self.enumerated }

    pub fn read(&mut self, off: u32) -> u32 {
        let v = match off {
            0x000 => {
                // CONIDSTS (16), ASESVLD (18), BSESVLD (19) are the PHY's inputs
                (self.gotgctl & !((1 << 16) | (3 << 18))) | (u32::from(self.iddig) << 16) | (u32::from(self.avalid) << 18) | (u32::from(self.bvalid) << 19)
            }
            0x004 => self.gotgint,
            0x008 => self.gahbcfg,
            0x00c => self.gusbcfg,
            0x010 => AHBIDL,   // resets and flushes complete at once; the AHB master is idle
            0x014 => self.gintsts(),
            0x018 => self.gintmsk,
            0x01c => self.rx.front().map_or(0, |e| e.status),
            0x020 => self.pop_rx_status(),
            0x024 => self.grxfsiz,
            0x028 => self.gnptxfsiz,
            0x02c => (4 << 16) | (self.gnptxfsiz >> 16),   // GNPTXSTS: queue and FIFO space (host mode)
            0x040..=0x050 => self.ids[(off as usize - 0x40) / 4],
            0x05c => self.gdfifocfg,
            0x100 => self.hptxfsiz,
            0x104..=0x110 => self.dieptxf[((off - 0x104) / 4) as usize],
            0x400..=0x5ff => self.host.read(off).unwrap_or_else(|| self.regs.read(off)),
            0x800 => self.dcfg,
            0x804 => (self.dctl & !(3 << 2)) | (u32::from(self.global_in_nak) << 2) | (u32::from(self.global_out_nak) << 3),
            0x808 => u32::from(self.suspended) | if self.enumerated { SPEED_FS_48MHZ << 1 } else { 0 } | (u32::from(self.frame) << 8),
            0x810 => self.diepmsk,
            0x814 => self.doepmsk,
            0x818 => self.daint(),
            0x81c => self.daintmsk,
            0x834 => self.diepempmsk,
            0x900..=0xaff if (((off - 0x900) / 0x20) as usize) < ENDPOINTS => {
                let n = ((off - 0x900) / 0x20) as usize; let e = &self.ep_in[n];
                match off & 0x1f {
                    0x00 => e.ctl | if n == 0 { USBAEP } else { 0 },
                    0x08 => self.diepint(n),
                    0x10 => e.tsiz,
                    0x14 => e.dma,
                    0x18 => self.tx_free(n) as u32,
                    _ => { crate::mmio::unmodelled(); 0 }
                }
            }
            0xb00..=0xcff if (((off - 0xb00) / 0x20) as usize) < ENDPOINTS => {
                let n = ((off - 0xb00) / 0x20) as usize; let e = &self.ep_out[n];
                match off & 0x1f { 0x00 => e.ctl | if n == 0 { USBAEP } else { 0 }, 0x08 => e.int, 0x10 => e.tsiz, 0x14 => e.dma, _ => { crate::mmio::unmodelled(); 0 } }
            }
            0xe00 => self.pcgcctl,
            // TRM §32.3.2.2: a read anywhere in a 4 KiB push/pop region pops the shared RX FIFO
            0x1000..=0x10fff => self.rx_data.pop_front().unwrap_or(0),
            _ => self.regs.fallback_read(off),
        };
        if self.log && !(0x1000..=0x10fff).contains(&off) { eprintln!("[usb-otg] rd {off:#05x} -> {v:#010x}"); }
        v
    }

    pub fn write(&mut self, off: u32, v: u32) {
        if self.log && !(0x1000..=0x10fff).contains(&off) { eprintln!("[usb-otg] wr {off:#05x} <- {v:#010x}"); }
        match off {
            0x000 => self.gotgctl = v,
            0x004 => self.gotgint &= !v,
            0x008 => self.gahbcfg = v,
            0x00c => self.gusbcfg = v,
            0x010 => {
                if v & CSRST != 0 { self.soft_reset(); return; }
                if v & RXFFLSH != 0 { self.rx.clear(); self.rx_data.clear(); }
                if v & TXFFLSH != 0 {
                    let f = (v >> 6) & 0x1f;
                    for (n, e) in self.ep_in.iter_mut().enumerate() {
                        let fnum = if n == 0 { 0 } else { (e.ctl >> 22) & 0xf };
                        if f == 0x10 || f == fnum { e.fifo.clear(); e.packets.clear(); e.partial = 0; }
                    }
                }
            }
            0x014 => { self.gintsts &= !(v & GINTSTS_W1C); if v & DISCONNINT != 0 { self.host.disconnected = false; } }
            0x018 => self.gintmsk = v,
            0x024 => self.grxfsiz = v & 0xffff,
            0x028 => self.gnptxfsiz = v,
            0x05c => self.gdfifocfg = v,
            0x100 => self.hptxfsiz = v,
            0x104..=0x110 => self.dieptxf[((off - 0x104) / 4) as usize] = v,
            0x400..=0x5ff => if !self.host.write(off, v) { self.regs.write(off, v) },
            0x800 => {
                self.dcfg = v;
                let a = ((v >> 4) & 0x7f) as u8;
                if a != self.address { self.address_pending = Some(a); } else { self.address_pending = None; }
            }
            0x804 => {
                // the global NAK set/clear bits act and read back as 0; the status bits are read-only
                if v & SGINAK != 0 { self.global_in_nak = true; }
                if v & CGINAK != 0 { self.global_in_nak = false; }
                if v & SGONAK != 0 { self.global_out_nak = true; }
                if v & CGONAK != 0 { self.global_out_nak = false; }
                self.dctl = v & !(SGINAK | CGINAK | SGONAK | CGONAK | (1 << 11) | (3 << 2));
            }
            0x810 => self.diepmsk = v,
            0x814 => self.doepmsk = v,
            0x81c => self.daintmsk = v,
            0x834 => self.diepempmsk = v,
            0x900..=0xaff if (((off - 0x900) / 0x20) as usize) < ENDPOINTS => {
                let n = ((off - 0x900) / 0x20) as usize;
                match off & 0x1f {
                    0x00 => {
                        let dma = self.gahbcfg & DMAEN != 0;
                        let e = &mut self.ep_in[n];
                        let was = e.ctl & EPENA != 0;
                        Self::write_ctl(&mut e.ctl, &mut e.int, v, INEPNE);
                        // enabling a transfer in buffer DMA mode starts fetching it
                        if dma && !was && e.ctl & EPENA != 0 { e.dma_left = Self::tsiz(n, false, e.tsiz).0; }
                        if e.ctl & EPENA == 0 { e.dma_left = 0; }
                    }
                    0x08 => self.ep_in[n].int &= !v,
                    0x10 => self.ep_in[n].tsiz = v,
                    0x14 => self.ep_in[n].dma = v,
                    _ => crate::mmio::unmodelled(),
                }
            }
            0xb00..=0xcff if (((off - 0xb00) / 0x20) as usize) < ENDPOINTS => {
                let n = ((off - 0xb00) / 0x20) as usize; let e = &mut self.ep_out[n];
                match off & 0x1f {
                    0x00 => Self::write_ctl(&mut e.ctl, &mut e.int, v, 0),
                    0x08 => e.int &= !v,
                    0x10 => e.tsiz = v,
                    0x14 => e.dma = v,
                    _ => crate::mmio::unmodelled(),
                }
            }
            0xe00 => self.pcgcctl = v,
            // TRM §32.3.2.2: a write to the 4 KiB region of endpoint n pushes its TX FIFO
            0x1000..=0x10fff => {
                let n = ((off >> 12) - 1) as usize;
                if n < ENDPOINTS && self.tx_free(n) > 0 {
                    self.ep_in[n].fifo.push_back(v);
                    self.packet_written(n, 4);
                }
            }
            _ => self.regs.fallback_write(off, v),
        }
    }

    /// Bytes have gone into IN endpoint `n`'s TX FIFO (a word from the CPU, or a packet the DMA
    /// fetched). Once they make the next packet whole — the smaller of what is left of the
    /// transfer and a maximum-size packet — it is ready to go, and DIEPTSIZn.XferSize counts it
    /// off: XferSize falls as packets are written into the FIFO, PktCnt as they are sent. TinyUSB's
    /// slave-mode TXFE handler relies on that: it writes packets while PktCnt says some are
    /// unsent and stops the TXFE interrupt once XferSize reads 0 (dcd_dwc2.c in espressif/tinyusb
    /// v0.15.0.10, handle_epin_ints
    /// <https://github.com/espressif/tinyusb/blob/33d36cb23d6f8415d0e8a09d15a5e6cd8c0a6d05/src/portable/synopsys/dwc2/dcd_dwc2.c#L1243-L1287>).
    fn packet_written(&mut self, n: usize, bytes: u32) {
        let mps = Self::mps(n, self.ep_in[n].ctl) as u32;
        let e = &mut self.ep_in[n];
        let (size, pkts) = Self::tsiz(n, false, e.tsiz);
        let next = size.min(mps);
        if next == 0 { return; }
        e.partial += bytes;
        if e.partial >= next {
            e.partial = 0;
            e.packets.push_back(next as u16);
            Self::set_tsiz(n, false, &mut e.tsiz, size - next, pkts);
        }
    }

    /// A D{IE,OE}PCTL write: the stored fields, and the action bits (CNAK/SNAK set or clear the
    /// NAK status, EPDIS disables an enabled endpoint and reports it, EPENA enables, SetD0PID /
    /// SetEvenFr and SetD1PID / SetOddFr set DPID / EONum). Setting NAK takes effect at once
    /// (`nak_effective` is DIEPINT.INEPNE for IN endpoints).
    fn write_ctl(ctl: &mut u32, int: &mut u32, v: u32, nak_effective: u32) {
        let mut c = (*ctl & !EPCTL_STORED) | (v & EPCTL_STORED);
        if v & SEVNFRM != 0 { c &= !EONUM; }
        if v & SODDFRM != 0 { c |= EONUM; }
        if v & CNAK != 0 { c &= !NAKSTS; }
        if v & SNAK != 0 { c |= NAKSTS; *int |= nak_effective; }
        if v & EPDIS != 0 && c & EPENA != 0 { c &= !EPENA; *int |= EPDISD; }
        if v & EPENA != 0 { c |= EPENA; }
        *ctl = c;
    }

    /// GRXSTSP: pop the top status entry; its data becomes readable through the FIFO windows.
    /// Popping an "OUT transfer completed" or "setup stage done" entry raises the endpoint's
    /// XferCompl or SETUP interrupt (TinyUSB dcd_dwc2.c handle_rxflvl_irq relies on this order).
    fn pop_rx_status(&mut self) -> u32 {
        let Some(e) = self.rx.pop_front() else { return 0 };
        self.rx_data = e.data.into();
        let n = (e.status & 0xf) as usize;
        match (e.status >> 17) & 0xf {
            PKT_OUT_DONE if n < ENDPOINTS => {
                let ep = &mut self.ep_out[n];
                ep.int |= XFRC;
                ep.ctl = (ep.ctl & !EPENA) | NAKSTS;
            }
            PKT_SETUP_DONE => self.ep_out[0].int |= SETUP_DONE_INT,
            _ => {}
        }
        e.status
    }

    /// Buffer DMA (TRM v1.8 §32.3.5.2): the next memory access the core's DMA engine makes, with
    /// its effect on the endpoint registers already applied. Received packets leave the RX FIFO
    /// for the buffer DOEPDMAn points to, in order, while their endpoint is enabled; enabled IN
    /// transfers are fetched from DIEPDMAn into their TX FIFO a packet at a time as space allows.
    /// A SETUP written to memory completes EP0 OUT's transfer (XferCompl with SetupPktRcvd, the
    /// pair the Linux dwc2 gadget driver filters, "Don't process XferCompl interrupt if it is a
    /// setup packet"); the setup stage's end raises SETUP as in slave mode.
    pub fn dma_next(&mut self) -> Option<DmaOp> {
        if self.gahbcfg & DMAEN == 0 { return None; }
        while let Some(e) = self.rx.front() {
            let n = (e.status & 0xf) as usize;
            if n >= ENDPOINTS { self.rx.pop_front(); continue; }
            match (e.status >> 17) & 0xf {
                PKT_SETUP_DATA | PKT_OUT_DATA if self.ep_out[n].ctl & EPENA == 0 => break,   // waits for a buffer
                PKT_SETUP_DATA => {
                    let e = self.rx.pop_front().unwrap();
                    let o = &mut self.ep_out[n];
                    let addr = o.dma; o.dma = o.dma.wrapping_add(8);
                    let (size, pkts) = Self::tsiz(n, true, o.tsiz);
                    Self::set_tsiz(n, true, &mut o.tsiz, size.saturating_sub(8), pkts.saturating_sub(1));
                    if pkts <= 1 { o.ctl = (o.ctl & !EPENA) | NAKSTS; o.int |= XFRC; }
                    o.int |= STPKTRX;
                    return Some(DmaOp::Store { ep: n, addr, data: e.data.iter().flat_map(|w| w.to_le_bytes()).collect() });
                }
                PKT_OUT_DATA => {
                    let e = self.rx.pop_front().unwrap();
                    let len = ((e.status >> 4) & 0x7ff) as usize;
                    let o = &mut self.ep_out[n];
                    let addr = o.dma; o.dma = o.dma.wrapping_add(len as u32);
                    let mut data: Vec<u8> = e.data.iter().flat_map(|w| w.to_le_bytes()).collect();
                    data.truncate(len);
                    if data.is_empty() { continue; }
                    return Some(DmaOp::Store { ep: n, addr, data });
                }
                _ => { self.pop_rx_status(); self.rx_data.clear(); }
            }
        }
        for n in 0..ENDPOINTS {
            let e = &self.ep_in[n];
            if e.ctl & EPENA == 0 || e.dma_left == 0 { continue; }
            let len = (e.dma_left as usize).min(Self::mps(n, e.ctl));
            if self.tx_free(n) < len.div_ceil(4) { continue; }
            return Some(DmaOp::Fetch { ep: n, addr: e.dma, len });
        }
        None
    }
    /// The bytes a `DmaOp::Fetch` read.
    pub fn dma_fetched(&mut self, ep: usize, data: &[u8]) {
        let e = &mut self.ep_in[ep];
        for c in data.chunks(4) { let mut w = [0u8; 4]; w[..c.len()].copy_from_slice(c); e.fifo.push_back(u32::from_le_bytes(w)); }
        e.dma = e.dma.wrapping_add(data.len() as u32);
        e.dma_left = e.dma_left.saturating_sub(data.len() as u32);
        self.packet_written(ep, data.len() as u32);
    }
    /// A DMA access hit no memory: the endpoint reports an AHB error and stops.
    pub fn dma_failed(&mut self, op: &DmaOp) {
        match *op {
            DmaOp::Fetch { ep, .. } => { let e = &mut self.ep_in[ep]; e.int |= AHBERR; e.dma_left = 0; e.ctl &= !EPENA; }
            DmaOp::Store { ep, .. } => { let e = &mut self.ep_out[ep]; e.int |= AHBERR; e.ctl &= !EPENA; }
        }
    }

    /// Host mode with the root port powered: frames run, a device may attach.
    pub fn host_powered(&self) -> bool { self.host_mode() && self.host.powered() }

    /// One frame of host mode against the device on the port's wires (`dev`, none when nothing
    /// is there), with the core's DMA reaching memory through `mem`.
    pub fn host_frame(&mut self, mem: &mut dyn DmaMem, dev: Option<&mut (dyn UsbPort + Send)>, now_us: u64) {
        if !self.host_mode() { return; }
        if self.host.frame(mem, dev, now_us, self.log) { self.gintsts |= SOF; }
    }

    /// Drivers write DCFG.DevAddr when SET_ADDRESS arrives, before its status stage (TinyUSB
    /// dcd_set_address, Linux dwc2 gadget), yet the status stage still goes to address 0
    /// (USB 2.0 §9.4.6): the new address takes effect once a status IN on EP0 has completed.
    fn addressed(&self, addr: u8) -> bool { self.pullup() && self.enumerated && self.address == addr }

    /// A token to EP0 after a SETUP closes the setup stage (the core cannot know earlier that no
    /// further SETUP follows): its "setup stage done" entry goes into the RX FIFO now.
    fn close_setup_stage(&mut self, ep: u8) {
        if ep == 0 && self.setup_stage_open {
            self.setup_stage_open = false;
            self.rx.push_back(RxEntry { status: PKT_SETUP_DONE << 17, data: Vec::new() });
        }
    }
    fn activity(&mut self) {
        self.idle_frames = 0;
        if self.suspended { self.suspended = false; self.gintsts |= WKUINT; }
    }
}

impl UsbPort for Dwc2 {
    fn attached(&self) -> bool { self.pullup() }

    fn reset_begin(&mut self) {
        // USB reset: address 0 again, endpoints other than EP0 deactivated
        self.idle_frames = 0; self.suspended = false; self.enumerated = false; self.setup_stage_open = false;
        self.address = 0; self.address_pending = None;
        for n in 1..ENDPOINTS { self.ep_in[n].ctl &= !USBAEP; self.ep_out[n].ctl &= !USBAEP; }
        self.gintsts |= USBRST;
        if self.log { eprintln!("[usb-otg] bus reset"); }
    }
    fn reset_end(&mut self) {
        self.enumerated = true;
        self.gintsts |= ENUMDNE;
    }
    fn sof(&mut self, frame: u16) {
        self.activity();
        self.frame = frame & 0x7ff;
        self.gintsts |= SOF;
    }
    fn idle(&mut self) {
        self.idle_frames += 1;
        // USB 2.0 §7.1.7.6: suspend after 3 ms of idle bus; the core reports early suspend first
        if self.idle_frames == 3 && self.pullup() && !self.suspended {
            self.suspended = true;
            self.gintsts |= ESUSP | USBSUSP;
        }
    }

    fn setup(&mut self, addr: u8, packet: [u8; 8]) -> Handshake {
        if !self.addressed(addr) { return Handshake::Timeout; }
        self.activity();
        // A device must accept every SETUP (USB 2.0 §8.5.3); the core keeps room for them
        // (TinyUSB sizes the RX FIFO with 13 words reserved for three of them).
        let words = vec![u32::from_le_bytes(packet[0..4].try_into().unwrap()), u32::from_le_bytes(packet[4..8].try_into().unwrap())];
        self.rx.push_back(RxEntry { status: (PKT_SETUP_DATA << 17) | (8 << 4), data: words });
        self.setup_stage_open = true;
        let o = &mut self.ep_out[0];
        let supcnt = (o.tsiz >> 29) & 3;
        o.tsiz = (o.tsiz & !(3 << 29)) | (supcnt.saturating_sub(1) << 29);
        // A SETUP clears a STALL on the control endpoint and starts a new control transfer:
        // both directions NAK until software has seen it and re-armed them. (STALL clearing is
        // the databook's; NAKing until re-armed is a guess consistent with every driver.)
        for ctl in [&mut self.ep_out[0].ctl, &mut self.ep_in[0].ctl] { *ctl = (*ctl & !STALL) | NAKSTS; }
        if self.log { eprintln!("[usb-otg] SETUP {packet:02x?}"); }
        Handshake::Ack
    }

    fn out(&mut self, addr: u8, ep: u8, data: &[u8]) -> Handshake {
        if !self.addressed(addr) || ep as usize >= ENDPOINTS { return Handshake::Timeout; }
        self.activity();
        self.close_setup_stage(ep);
        let n = ep as usize;
        let ctl = self.ep_out[n].ctl;
        if ctl & STALL != 0 { return Handshake::Stall; }
        let (size, pkts) = Self::tsiz(n, true, self.ep_out[n].tsiz);
        if ctl & EPENA == 0 || ctl & NAKSTS != 0 || self.global_out_nak || pkts == 0 { return Handshake::Nak; }
        let words = data.len().div_ceil(4);
        if self.rx_free() < words + 2 { return Handshake::Nak; }   // TRM table 32.3-1: a full RX FIFO NAKs
        let mut payload = Vec::with_capacity(words);
        for c in data.chunks(4) { let mut w = [0u8; 4]; w[..c.len()].copy_from_slice(c); payload.push(u32::from_le_bytes(w)); }
        self.rx.push_back(RxEntry { status: (PKT_OUT_DATA << 17) | ((data.len() as u32) << 4) | n as u32, data: payload });
        let left = size.saturating_sub(data.len() as u32);
        Self::set_tsiz(n, true, &mut self.ep_out[n].tsiz, left, pkts - 1);
        // a transfer ends with its last packet or a short one
        if pkts == 1 || data.len() < Self::mps(n, ctl) {
            self.rx.push_back(RxEntry { status: (PKT_OUT_DONE << 17) | n as u32, data: Vec::new() });
            // no more packets until software re-arms the endpoint
            let (size, _) = Self::tsiz(n, true, self.ep_out[n].tsiz);
            Self::set_tsiz(n, true, &mut self.ep_out[n].tsiz, size, 0);
        }
        Handshake::Ack
    }

    fn input(&mut self, addr: u8, ep: u8) -> Result<Vec<u8>, Handshake> {
        if !self.addressed(addr) || ep as usize >= ENDPOINTS { return Err(Handshake::Timeout); }
        self.activity();
        self.close_setup_stage(ep);
        let n = ep as usize;
        let ctl = self.ep_in[n].ctl;
        if ctl & STALL != 0 { return Err(Handshake::Stall); }
        if self.ep_in[n].fifo.is_empty() { self.ep_in[n].int |= ITTXFE; }
        let (size, pkts) = Self::tsiz(n, false, self.ep_in[n].tsiz);
        // An isochronous packet goes out in the frame whose parity DIEPCTL.EONum names (the
        // even/odd frame TinyUSB and the Linux gadget driver pick with SetEvenFr / SetOddFr).
        // Isochronous transactions have no handshake (USB 2.0 §8.5.5): an IN token the endpoint
        // has nothing for gets a zero-length packet (a guess at what the core sends; the host
        // treats it as an empty payload either way). The packet stays for a frame of its parity.
        let iso = n != 0 && (ctl >> 18) & 3 == 1;
        let none = if iso { Ok(Vec::new()) } else { Err(Handshake::Nak) };
        if ctl & EPENA == 0 || ctl & NAKSTS != 0 || self.global_in_nak || pkts == 0 { return none; }
        if iso && (ctl & EONUM != 0) != (self.frame & 1 != 0) { return none; }
        let e = &mut self.ep_in[n];
        // the next whole packet in the FIFO; a zero-length one needs nothing written. Until a
        // packet is whole the core NAKs.
        let len = match e.packets.front() {
            Some(&l) => usize::from(l),
            None if size == 0 && e.partial == 0 => 0,
            None => return none,
        };
        e.packets.pop_front();
        let words = len.div_ceil(4).min(e.fifo.len());
        let mut bytes: Vec<u8> = e.fifo.drain(..words).flat_map(u32::to_le_bytes).collect();
        bytes.truncate(len);
        Self::set_tsiz(n, false, &mut e.tsiz, size, pkts - 1);
        if pkts == 1 { e.ctl &= !EPENA; e.int |= XFRC; }
        if n == 0 && len == 0 { if let Some(a) = self.address_pending.take() { self.address = a; } }
        Ok(bytes)
    }
}

impl Device for Dwc2 {
    fn read(&mut self, off: u32) -> u32 { Dwc2::read(self, off) }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect { Dwc2::write(self, off, v); WriteEffect::NONE }
    fn irq_sources(&self) -> u64 { self.irq() as u64 }
    fn debug(&mut self, on: bool) { self.log = on; }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The core as TinyUSB's slave-mode driver leaves it after dcd_init and a bus reset.
    fn ready() -> Dwc2 {
        let mut d = Dwc2::new();
        d.bvalid = true;
        d.write(0x00c, 1 << 30);                     // force device mode
        d.write(0x008, 1 | (1 << 7));                // GINT, TXFE when completely empty
        d.write(0x018, RXFLVL | USBRST | ENUMDNE | IEPINT | OEPINT);
        d.write(0x024, 64);
        d.write(0x028, (16 << 16) | 64);             // EP0 TX FIFO: 16 words at 64
        d.reset_begin(); d.reset_end();
        d.write(0x81c, 0x0001_0001);                 // EP0 IN and OUT
        d.write(0x814, SETUP_DONE_INT | XFRC);
        d.write(0x810, XFRC);
        d.write(0xb10, 3 << 29);                     // three SETUPs
        d
    }

    #[test]
    fn identifies_as_the_s3_core() {
        let mut d = Dwc2::new();
        assert_eq!(d.read(0x040) & 0xffff_0000, 0x4f54_0000);
        assert_eq!((d.read(0x048) >> 10) & 0xf, 6, "seven endpoints");
        assert_eq!((d.read(0x048) >> 3) & 3, 2, "internal DMA architecture");
        assert_eq!(d.read(0x010) & AHBIDL, AHBIDL);
    }

    #[test]
    fn setup_is_read_from_the_rx_fifo_and_done_follows_the_next_token() {
        let mut d = ready();
        assert!(d.attached());
        assert_eq!(d.setup(0, [0x80, 6, 0, 1, 0, 0, 64, 0]), Handshake::Ack);
        assert!(d.irq() && d.read(0x014) & RXFLVL != 0);
        let st = d.read(0x020);
        assert_eq!(((st >> 17) & 0xf, (st >> 4) & 0x7ff), (PKT_SETUP_DATA, 8));
        assert_eq!([d.read(0x1000), d.read(0x1000)], [0x0100_0680, 0x0040_0000]);
        assert_eq!(d.read(0x014) & RXFLVL, 0);
        // the data stage's first IN closes the setup stage, and NAKs: EP0 IN is not armed
        assert_eq!(d.input(0, 0), Err(Handshake::Nak));
        assert_eq!((d.read(0x020) >> 17) & 0xf, PKT_SETUP_DONE);
        assert_eq!(d.read(0xb08) & SETUP_DONE_INT, SETUP_DONE_INT);
        assert_ne!(d.read(0x818) & (1 << 16), 0);
        assert_ne!(d.read(0x014) & OEPINT, 0);
        d.write(0xb08, SETUP_DONE_INT);
        assert_eq!(d.read(0x014) & OEPINT, 0);
    }

    #[test]
    fn in_transfer_sends_whole_packets_from_the_tx_fifo() {
        let mut d = ready();
        d.write(0x910, (1 << 19) | 5);                // one packet, 5 bytes
        d.write(0x900, EPENA | CNAK);
        d.write(0x834, 1);
        assert_ne!(d.read(0x908) & TXFE, 0, "empty FIFO asks for data");
        assert_ne!(d.read(0x014) & IEPINT, 0);
        d.write(0x1000, u32::from_le_bytes(*b"hell"));
        assert_eq!(d.input(0, 0), Err(Handshake::Nak), "half a packet is not sent");
        d.write(0x1000, u32::from(b'o'));
        assert_eq!(d.input(0, 0), Ok(b"hello".to_vec()));
        assert_eq!(d.read(0x908) & XFRC, XFRC);
        assert_eq!(d.read(0x900) & EPENA, 0);
        assert_eq!(d.input(0, 0), Err(Handshake::Nak));
    }

    #[test]
    fn xfer_size_counts_packets_into_the_fifo_and_pkt_cnt_out_of_it() {
        let mut d = ready();
        d.write(0x910, (1 << 19) | 9);                // one packet, 9 bytes
        d.write(0x900, EPENA | CNAK);
        for w in [0x0403_0201, 0x0807_0605] { d.write(0x1000, w); }
        assert_eq!(d.read(0x910), (1 << 19) | 9, "two words are not a packet yet");
        d.write(0x1000, 9);
        assert_eq!(d.read(0x910), 1 << 19, "XferSize is counted off once the packet is in the FIFO");
        assert_eq!(d.input(0, 0), Ok(vec![1, 2, 3, 4, 5, 6, 7, 8, 9]));
        assert_eq!(d.read(0x910), 0);
        assert_eq!(d.read(0x918), 16, "the FIFO is empty again");
    }

    #[test]
    fn isochronous_in_goes_out_in_the_frame_of_its_parity() {
        let mut d = ready();
        d.write(0x104, (64 << 16) | 128);             // DIEPTXF1: 64 words
        d.write(0x930, (1 << 19) | 4);
        d.write(0x920, EPENA | CNAK | USBAEP | 256 | (1 << 18) | (1 << 22) | SODDFRM);
        assert_ne!(d.read(0x920) & EONUM, 0);
        d.write(0x2000, 0xdead_beef);
        d.sof(2);
        assert_eq!(d.input(0, 1), Ok(Vec::new()), "an even frame gets a zero-length packet");
        d.sof(3);
        assert_eq!(d.input(0, 1), Ok(0xdead_beefu32.to_le_bytes().to_vec()));
        assert_eq!(d.read(0x928) & XFRC, XFRC);
        d.sof(4);
        assert_eq!(d.input(0, 1), Ok(Vec::new()), "nothing armed: zero-length again");
    }

    #[test]
    fn out_transfer_ends_with_a_short_packet() {
        let mut d = ready();
        d.write(0xb00 + 0x20 + 0x10, (4 << 19) | 256);
        d.write(0xb20, EPENA | CNAK | USBAEP | 64 | (2 << 18));
        assert_eq!(d.out(0, 1, &[1, 2, 3]), Handshake::Ack);
        let st = d.read(0x020);
        assert_eq!(((st >> 17) & 0xf, (st >> 4) & 0x7ff, st & 0xf), (PKT_OUT_DATA, 3, 1));
        assert_eq!(d.read(0x1000), 0x0003_0201);
        assert_eq!(d.read(0xb30) & 0x7_ffff, 253, "transfer size counts down");
        assert_eq!((d.read(0x020) >> 17) & 0xf, PKT_OUT_DONE);
        assert_eq!(d.read(0xb28) & XFRC, XFRC);
        assert_eq!(d.out(0, 1, &[4]), Handshake::Nak, "disabled after completion");
    }

    #[test]
    fn new_address_applies_after_the_status_stage() {
        let mut d = ready();
        d.write(0x800, 5 << 4);
        assert_eq!(d.setup(5, [0; 8]), Handshake::Timeout, "still at address 0");
        d.write(0x910, 1 << 19);
        d.write(0x900, EPENA | CNAK);
        assert_eq!(d.input(0, 0), Ok(Vec::new()));
        assert_eq!(d.setup(0, [0; 8]), Handshake::Timeout);
        assert_eq!(d.setup(5, [0; 8]), Handshake::Ack);
    }

    /// Carry out the core's DMA against a flat memory.
    fn run_dma(d: &mut Dwc2, mem: &mut [u8]) {
        while let Some(op) = d.dma_next() {
            match op {
                DmaOp::Fetch { ep, addr, len } => { let a = addr as usize; let data = mem[a..a + len].to_vec(); d.dma_fetched(ep, &data); }
                DmaOp::Store { addr, data, .. } => { let a = addr as usize; mem[a..a + data.len()].copy_from_slice(&data); }
            }
        }
    }

    #[test]
    fn buffer_dma_moves_setups_and_packets_through_memory() {
        let mut d = ready();
        let mut mem = vec![0u8; 512];
        d.write(0x008, 1 | DMAEN);
        // TinyUSB dma_setup_prepare: one SETUP of 8 bytes into a buffer at 0x40
        d.write(0xb10, (1 << 29) | (1 << 19) | 8);
        d.write(0xb14, 0x40);
        d.write(0xb00, EPENA | USBAEP);
        assert_eq!(d.setup(0, [0x80, 6, 0, 1, 0, 0, 18, 0]), Handshake::Ack);
        run_dma(&mut d, &mut mem);
        assert_eq!(&mem[0x40..0x48], &[0x80, 6, 0, 1, 0, 0, 18, 0]);
        assert_eq!(d.read(0xb08) & (XFRC | STPKTRX), XFRC | STPKTRX);
        assert_eq!(d.read(0xb00) & EPENA, 0);
        // the data stage: 18 bytes from memory at 0x100 go out in one packet
        mem[0x100..0x112].copy_from_slice(&[7; 18]);
        d.write(0x910, (1 << 19) | 18);
        d.write(0x914, 0x100);
        d.write(0x900, EPENA | CNAK);
        assert_eq!(d.input(0, 0), Err(Handshake::Nak), "not fetched yet");
        run_dma(&mut d, &mut mem);
        assert_eq!(d.read(0xb08) & SETUP_DONE_INT, SETUP_DONE_INT, "the IN closed the setup stage");
        assert_eq!(d.input(0, 0), Ok(vec![7; 18]));
        assert_eq!(d.read(0x908) & XFRC, XFRC);
        assert_eq!(d.read(0x914), 0x112);
        // an OUT transfer lands in its buffer
        d.write(0xb30, (1 << 19) | 64);
        d.write(0xb34, 0x180);
        d.write(0xb20, EPENA | CNAK | USBAEP | 64 | (2 << 18));
        assert_eq!(d.out(0, 1, b"abc"), Handshake::Ack);
        run_dma(&mut d, &mut mem);
        assert_eq!(&mem[0x180..0x183], b"abc");
        assert_eq!(d.read(0xb28) & XFRC, XFRC);
        assert_eq!(d.read(0xb30) & 0x7_ffff, 61);
    }

    #[test]
    fn soft_disconnect_and_wrong_address_are_invisible() {
        let mut d = ready();
        assert_eq!(d.setup(5, [0; 8]), Handshake::Timeout);
        d.write(0x804, SDIS);
        assert!(!d.attached());
        d.write(0x804, 0);
        d.bvalid = false;
        assert!(!d.attached(), "no B session, no pull-up");
    }

    #[test]
    fn three_idle_frames_suspend_and_sof_resumes() {
        let mut d = ready();
        d.write(0x014, u32::MAX);
        for _ in 0..3 { d.idle(); }
        assert_ne!(d.read(0x014) & USBSUSP, 0);
        assert_eq!(d.read(0x808) & 1, 1);
        d.sof(7);
        assert_ne!(d.read(0x014) & WKUINT, 0);
        assert_eq!(d.read(0x808) & 1, 0);
        assert_eq!((d.read(0x808) >> 8) & 0x3fff, 7);
    }
}
