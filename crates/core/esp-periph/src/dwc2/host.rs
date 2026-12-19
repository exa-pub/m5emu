//! The DWC2 core in host mode, as ESP-IDF's USB host stack drives it on the ESP32-S2 and S3: one
//! root port (HPRT), eight host channels, and scatter/gather DMA ("descriptor DMA"), the only DMA
//! mode the stack uses in host mode. The device on the other end of the port is an
//! `esp_periph::UsbPort`; the core runs a frame of transactions against it every millisecond.
//!
//! Register layout, bit fields and the descriptor (qTD) format are the ones ESP-IDF's HAL uses,
//! at the commit the xiaozhi v2.6.0 images were built from (IDF v6.1-1055-gf0114250e20):
//! - `components/soc/esp32s3/include/soc/usb_dwc_struct.h` (HPRT, HCCHAR, HCINT, HCTSIZ, HCDMA)
//!   <https://github.com/espressif/esp-idf/blob/f0114250e205e33a945e2f3e7ec40085c5a029a2/components/soc/esp32s3/include/soc/usb_dwc_struct.h#L366-L540>
//! - `components/esp_hal_usb/esp32s3/include/hal/usb_dwc_ll.h`: the W1C bits of HPRT (L80-L85),
//!   the channel interrupt bits and which of them scatter/gather can unmask (L87-L114), the qTD
//!   (L127-L176), NTD in HCTSIZ[15:8] and SCHED_INFO in [7:0] (`usb_dwc_ll_hctsiz_set_qtd_list_len`),
//!   the qTD list base in HCDMA[31:9] and the current qTD (CTD) in [8:3]
//!   (`usb_dwc_ll_hcdma_set_qtd_list_addr`), the qTD status codes (`USB_DWC_LL_QTD_STATUS_*`)
//!   <https://github.com/espressif/esp-idf/blob/f0114250e205e33a945e2f3e7ec40085c5a029a2/components/esp_hal_usb/esp32s3/include/hal/usb_dwc_ll.h>
//! - `components/esp_hal_usb/usb_dwc_hal.c`: what the hardware does that the HAL relies on
//!   (L56-L80: errors halt the channel and set CHHLTD beside their own bit; BNA does not halt;
//!   a bad qTD list address reads as an inactive qTD and gives BNA; bad buffer addresses give no
//!   error; L534-L548: XferCompl without a halt only for a short IN packet in a qTD without
//!   halt-on-complete) and in what order it decodes port and channel events (L433-L483)
//!   <https://github.com/espressif/esp-idf/blob/f0114250e205e33a945e2f3e7ec40085c5a029a2/components/esp_hal_usb/usb_dwc_hal.c>
//! - the HCD (`espressif/usb` 1.6.0 `src/hcd_dwc.c`): setting PrtRst disables an enabled port,
//!   clearing it enables a connected one (`_port_cmd_reset`, L1327-L1400), clearing PrtPwr
//!   disconnects a connected device (`_port_cmd_power_off`), how it fills the qTD lists of each
//!   transfer type and which index it expects in HCDMA.CTD after a halt (L2361-L2720)
//!   <https://components.espressif.com/components/espressif/usb/versions/1.6.0>
//! - the Linux dwc2 driver for the descriptor bits the HAL leaves unnamed (status 1 is a packet
//!   error, the A bit is cleared when a qTD is done): `drivers/usb/dwc2/hw.h` L835-L849,
//!   `hcd_ddma.c` `dwc2_update_non_isoc_urb_state_ddma`
//!   <https://github.com/torvalds/linux/blob/v6.12/drivers/usb/dwc2/hw.h#L835-L849>
//!
//! The core works through a channel's qTD list from HCDMA.CTD: a qTD that is active moves its
//! bytes (an OUT qTD in packets of the endpoint's MPS, an IN qTD until it is full or a short packet
//! arrives), is written back with the A bit cleared and the bytes left in its size field, and
//! CTD moves on (wrapping after NTD). A qTD with IOC raises XferCompl, one with EOL (or the last
//! of the list) halts the channel. Control and bulk channels run in every frame as long as the
//! device does not NAK; an interrupt channel makes one transaction in each frame whose entry in
//! the periodic frame list (HFLBADDR, HCFG.FrListEn) has its bit. A NAK leaves the qTD active
//! and the channel waits for the next frame (a real core retries within the frame). Three
//! transactions in a row without an answer are XactErr ("excessive transaction errors").
//!
//! Not modelled: isochronous channels, split transactions and low speed, the port's suspend and
//! resume signalling beyond its register bits, the data toggle as an error source (packets are
//! never corrupted), PING.
use crate::usb::{Handshake, UsbPort};

// HPRT (usb_dwc_struct.h usb_dwc_hprt_reg_t)
pub const PRTCONNSTS: u32 = 1 << 0;
pub const PRTCONNDET: u32 = 1 << 1;
pub const PRTENA: u32 = 1 << 2;
pub const PRTENCHNG: u32 = 1 << 3;
const PRTOVRCURRCHNG: u32 = 1 << 5;
const PRTRES: u32 = 1 << 6;
const PRTSUSP: u32 = 1 << 7;
const PRTRST: u32 = 1 << 8;
/// PrtLnSts: bit 10 is D+, bit 11 D-; a full-speed device idles in J, D+ high
const LNSTS_J: u32 = 1 << 10;
const PRTPWR: u32 = 1 << 12;
const PRTTSTCTL: u32 = 0xf << 13;
/// PrtSpd = 1, full speed (usb_dwc_types.h USB_DWC_SPEED_FULL)
const SPD_FULL: u32 = 1 << 17;
/// the interrupt bits of HPRT, or'ed into GINTSTS.PrtInt
pub const HPRT_INTS: u32 = PRTCONNDET | PRTENCHNG | PRTOVRCURRCHNG;

// HCCHAR
const CHENA: u32 = 1 << 31;
const CHDIS: u32 = 1 << 30;
const EPDIR_IN: u32 = 1 << 15;
// HCINT (usb_dwc_ll.h USB_DWC_LL_INTR_CHAN_*)
const XFERCOMPL: u32 = 1 << 0;
const CHHLTD: u32 = 1 << 1;
const STALL: u32 = 1 << 3;
const NAK: u32 = 1 << 4;
const ACK: u32 = 1 << 5;
const XACTERR: u32 = 1 << 7;
const BBLERR: u32 = 1 << 8;
const BNAINTR: u32 = 1 << 11;
const XCS_XACT_ERR: u32 = 1 << 12;
// HCTSIZ.PID (Linux hw.h TSIZ_SC_MC_PID_*)
const PID_SHIFT: u32 = 29;
const PID_DATA0: u32 = 0;
const PID_DATA1: u32 = 2;
// HCFG
const PERSCHEDENA: u32 = 1 << 26;
// qTD status quadlet (usb_dwc_ll.h usb_dwc_ll_dma_qtd_t; Linux hw.h HOST_DMA_*)
const QTD_ACTIVE: u32 = 1 << 31;
const QTD_STS: u32 = 3 << 28;
const QTD_STS_PKTERR: u32 = 1 << 28;
const QTD_EOL: u32 = 1 << 26;
const QTD_IOC: u32 = 1 << 25;
const QTD_SETUP: u32 = 1 << 24;
const QTD_NBYTES: u32 = 0x1_ffff;

/// Host channels (GHWCFG2.NumHstChnl + 1).
pub const CHANNELS: usize = 8;
/// Packets a full-speed frame carries at most: 19 bulk packets of 64 bytes (USB 2.0 §5.8.4).
const FRAME_PACKETS: u32 = 19;
/// Transactions without an answer in a row before a channel gives up (the databook's three
/// strikes; Linux dwc2 hcd_intr.c counts the same).
const MAX_ERRORS: u8 = 3;

/// Memory as the core's DMA sees it. A failed access reads zeros and writes nothing: on the
/// ESP32-S2/S3 a bad address gives no error indication (usb_dwc_hal.c L68-L75).
pub trait DmaMem {
    fn read(&mut self, addr: u32, buf: &mut [u8]) -> bool;
    fn write(&mut self, addr: u32, data: &[u8]) -> bool;
}

#[derive(Clone, Default, emu_snap::Snap)]
struct Channel {
    hcchar: u32, hcint: u32, hcintmsk: u32, hctsiz: u32, hcdma: u32, hcdmab: u32,
    /// bytes of the current qTD moved so far (a NAKed qTD resumes there)
    done: u32,
    /// transactions in a row the device did not answer
    errors: u8,
}

/// What a transaction left the channel in.
enum Step { Progress, Wait, Halted }

#[derive(Clone, Default, emu_snap::Snap)]
pub struct HostPort {
    pub hcfg: u32, pub hfir: u32, pub haintmsk: u32, pub hflbaddr: u32,
    pub hprt: u32,
    chans: [Channel; CHANNELS],
    pub frame: u16,
    /// the port's reset began and the device has not seen it yet; the device is in reset
    reset_begun: bool, device_in_reset: bool,
    /// a device is on the port (as last seen at a frame)
    present: bool,
    /// GINTSTS.DisconnInt, latched
    pub disconnected: bool,
    pub transactions: u64,
}

impl HostPort {
    pub fn powered(&self) -> bool { self.hprt & PRTPWR != 0 }
    /// HAINT: a channel's bit is set while one of its unmasked interrupt bits is (XCS_XACT_ERR
    /// cannot be masked under scatter/gather, usb_dwc_ll.h L90-L100).
    pub fn haint(&self) -> u32 {
        let mut v = 0;
        for (n, c) in self.chans.iter().enumerate() { if c.hcint & (c.hcintmsk | XCS_XACT_ERR) != 0 { v |= 1 << n; } }
        v
    }

    pub fn read(&self, off: u32) -> Option<u32> {
        Some(match off {
            0x400 => self.hcfg,
            0x404 => self.hfir,
            0x408 => u32::from(self.frame),       // FrRem is not modelled: frames are whole
            0x410 => (8 << 16) | 0x100,           // HPTXSTS: queue and FIFO space free
            0x414 => self.haint(),
            0x418 => self.haintmsk,
            0x41c => self.hflbaddr,
            0x440 => self.hprt,
            0x500..=0x5ff => {
                let c = &self.chans[((off - 0x500) / 0x20) as usize];
                match off & 0x1f { 0x00 => c.hcchar, 0x08 => c.hcint, 0x0c => c.hcintmsk, 0x10 => c.hctsiz, 0x14 => c.hcdma, 0x1c => c.hcdmab, _ => 0 }
            }
            _ => return None,
        })
    }

    /// A register write; false when `off` is not a host register.
    pub fn write(&mut self, off: u32, v: u32) -> bool {
        match off {
            0x400 => self.hcfg = v,
            0x404 => self.hfir = v,
            0x418 => self.haintmsk = v & 0xff,
            0x41c => self.hflbaddr = v,
            0x440 => self.write_hprt(v),
            0x500..=0x5ff => {
                let n = ((off - 0x500) / 0x20) as usize;
                let c = &mut self.chans[n];
                match off & 0x1f {
                    0x00 => {
                        let enabled = c.hcchar & CHENA != 0;
                        if enabled && v & CHDIS != 0 {
                            // a halt request: the channel stops after the transaction in progress,
                            // which here is none, and reports it
                            c.hcchar = v & !(CHENA | CHDIS);
                            c.hcint |= CHHLTD;
                            c.done = 0;
                        } else if !enabled && v & CHENA != 0 && v & CHDIS == 0 {
                            c.hcchar = v;
                            c.done = 0; c.errors = 0;
                        } else {
                            // a disable of a halted channel does nothing (usb_dwc_hal.c L410-L416)
                            c.hcchar = (v & !(CHENA | CHDIS)) | (c.hcchar & CHENA);
                        }
                    }
                    0x08 => c.hcint &= !v,
                    0x0c => c.hcintmsk = v,
                    0x10 => c.hctsiz = v,
                    0x14 => c.hcdma = v,
                    _ => {}
                }
            }
            _ => return false,
        }
        true
    }

    fn write_hprt(&mut self, v: u32) {
        let old = self.hprt;
        // the change bits clear when written with 1; so does PrtEna, which disables the port
        let mut h = old & !(v & HPRT_INTS);
        if v & PRTENA != 0 && old & PRTENA != 0 { h &= !PRTENA; h |= PRTENCHNG; }
        h = (h & !(PRTRES | PRTRST | PRTPWR | PRTTSTCTL)) | (v & (PRTRES | PRTRST | PRTPWR | PRTTSTCTL));
        if v & PRTSUSP != 0 { h |= PRTSUSP; }
        // resume signalling ends the suspend when software stops driving it
        if old & PRTRES != 0 && v & PRTRES == 0 { h &= !PRTSUSP; }
        if old & PRTRST == 0 && v & PRTRST != 0 {
            // driving reset disables an enabled port
            if h & PRTENA != 0 { h &= !PRTENA; h |= PRTENCHNG; }
            self.reset_begun = true;
        }
        if old & PRTRST != 0 && v & PRTRST == 0 && h & PRTCONNSTS != 0 {
            // the reset ends: the port is enabled at the speed the device came up at
            h = (h & !(3 << 17)) | PRTENA | PRTENCHNG | SPD_FULL;
        }
        self.hprt = h;
        if old & PRTPWR != 0 && v & PRTPWR == 0 { self.connection(false); }
    }

    /// The device attached or went away.
    fn connection(&mut self, present: bool) {
        let conn = self.hprt & PRTCONNSTS != 0;
        if present && !conn {
            self.hprt |= PRTCONNSTS | PRTCONNDET | LNSTS_J;
        } else if !present && conn {
            self.hprt &= !(PRTCONNSTS | PRTENA | (3 << 10));
            self.disconnected = true;
            self.device_in_reset = false; self.reset_begun = false;
        }
        self.present = present;
    }

    /// One frame (1 ms) of the root port: connection, reset, SOF and the channels' transactions.
    /// `dev` is the device on the port's wires, if any; `now_us` the time the frame starts.
    pub fn frame(&mut self, mem: &mut dyn DmaMem, dev: Option<&mut (dyn UsbPort + Send)>, now_us: u64, log: bool) -> bool {
        let Some(dev) = dev else { self.connection(false); return false };
        let present = self.powered() && dev.attached();
        if present != self.present { self.connection(present); if log { eprintln!("[usb-otg] host port: device {}", if present { "attached" } else { "gone" }); } }
        if !present { return false; }
        dev.clock(now_us);
        if self.reset_begun { self.reset_begun = false; self.device_in_reset = true; dev.reset_begin(); }
        if self.hprt & PRTRST != 0 { return false; }
        if self.device_in_reset { self.device_in_reset = false; dev.reset_end(); if log { eprintln!("[usb-otg] host port: reset done"); } }
        if self.hprt & PRTENA == 0 || self.hprt & PRTSUSP != 0 { dev.idle(); return false; }
        self.frame = (self.frame + 1) & 0x3fff;
        dev.sof(self.frame & 0x7ff);
        let mut budget = FRAME_PACKETS;
        // periodic channels first, those the frame list schedules in this frame
        if self.hcfg & PERSCHEDENA != 0 {
            let len = 8u32 << ((self.hcfg >> 24) & 3);
            let mut entry = [0u8; 4];
            mem.read(self.hflbaddr.wrapping_add(4 * (u32::from(self.frame) % len)), &mut entry);
            let scheduled = u32::from_le_bytes(entry);
            for n in 0..CHANNELS {
                let c = &self.chans[n];
                if scheduled & (1 << n) == 0 || c.hcchar & CHENA == 0 || (c.hcchar >> 18) & 3 != 3 || budget == 0 { continue; }
                budget -= 1;
                self.step(n, mem, dev, log);
            }
        }
        // then control and bulk, in turn, until each waits or the frame is full
        let mut waiting = [false; CHANNELS];
        while budget > 0 {
            let mut any = false;
            for n in 0..CHANNELS {
                let c = &self.chans[n];
                if waiting[n] || c.hcchar & CHENA == 0 || !matches!((c.hcchar >> 18) & 3, 0 | 2) { continue; }
                if budget == 0 { break; }
                budget -= 1;
                any = true;
                if !matches!(self.step(n, mem, dev, log), Step::Progress) { waiting[n] = true; }
            }
            if !any { break; }
        }
        true
    }

    /// The channel halts: CHHLTD, ChEna cleared.
    fn halt(c: &mut Channel, bits: u32) -> Step {
        c.hcint |= bits | CHHLTD;
        c.hcchar &= !(CHENA | CHDIS);
        c.done = 0;
        Step::Halted
    }

    /// One transaction on channel `n`.
    fn step(&mut self, n: usize, mem: &mut dyn DmaMem, dev: &mut (dyn UsbPort + Send), log: bool) -> Step {
        self.transactions += 1;
        let c = &mut self.chans[n];
        let base = c.hcdma & !0x1ff;
        let ctd = (c.hcdma >> 3) & 0x3f;
        let ntd = (c.hctsiz >> 8) & 0xff;
        let qtd_addr = base.wrapping_add(8 * ctd);
        let mut q = [0u8; 8];
        mem.read(qtd_addr, &mut q);
        let status = u32::from_le_bytes([q[0], q[1], q[2], q[3]]);
        let buf = u32::from_le_bytes([q[4], q[5], q[6], q[7]]);
        if status & QTD_ACTIVE == 0 {
            // no buffer to work on: BNA, and the channel stops without CHHLTD
            c.hcint |= BNAINTR;
            c.hcchar &= !(CHENA | CHDIS);
            c.done = 0;
            return Step::Halted;
        }
        let (mps, ep, addr) = ((c.hcchar & 0x7ff) as usize, ((c.hcchar >> 11) & 0xf) as u8, ((c.hcchar >> 22) & 0x7f) as u8);
        let is_in = c.hcchar & EPDIR_IN != 0;
        let size = status & QTD_NBYTES;
        let pid = (c.hctsiz >> PID_SHIFT) & 3;
        let next_pid = if pid == PID_DATA0 { PID_DATA1 } else { PID_DATA0 };
        let answer = if status & QTD_SETUP != 0 && !is_in {
            let mut p = [0u8; 8];
            mem.read(buf, &mut p);
            if log { eprintln!("[usb-otg] ch{n} SETUP to {addr}: {p:02x?}"); }
            dev.setup(addr, p).into_result(()).map(|_| { c.done = size; (0, true) })
        } else if is_in {
            match dev.input(addr, ep) {
                Ok(d) => {
                    let left = size - c.done;
                    if d.len() as u32 > left {
                        // more than the qTD has room for: babble
                        let s = (status & !(QTD_ACTIVE | QTD_STS)) | QTD_STS_PKTERR;
                        mem.write(qtd_addr, &s.to_le_bytes());
                        return Self::halt(c, BBLERR);
                    }
                    mem.write(buf.wrapping_add(c.done), &d);
                    c.done += d.len() as u32;
                    Ok((d.len(), d.len() < mps || c.done == size))
                }
                Err(h) => Err(h),
            }
        } else {
            let len = ((size - c.done) as usize).min(mps);
            let mut d = vec![0u8; len];
            mem.read(buf.wrapping_add(c.done), &mut d);
            dev.out(addr, ep, &d).into_result(()).map(|_| { c.done += len as u32; (len, c.done == size) })
        };
        match answer {
            Ok((_, finished)) => {
                c.errors = 0;
                c.hcint |= ACK;
                c.hctsiz = (c.hctsiz & !(3 << PID_SHIFT)) | (next_pid << PID_SHIFT);
                c.hcdmab = buf.wrapping_add(c.done);
                if !finished { return Step::Progress; }
                // the qTD is done: written back inactive, with the bytes it did not move
                let left = size - c.done;
                let short = is_in && left != 0;
                let s = (status & !(QTD_ACTIVE | QTD_STS | QTD_NBYTES)) | left;
                mem.write(qtd_addr, &s.to_le_bytes());
                c.done = 0;
                let next = if ctd >= ntd { 0 } else { ctd + 1 };
                c.hcdma = base | (next << 3);
                if status & QTD_IOC != 0 { c.hcint |= XFERCOMPL; }
                if status & QTD_EOL != 0 || ctd >= ntd { return Self::halt(c, 0); }
                if short {
                    // a short IN packet ends the transfer: XferCompl, the channel stays enabled
                    c.hcint |= XFERCOMPL;
                    return Step::Wait;
                }
                Step::Progress
            }
            Err(Handshake::Nak) => { c.errors = 0; c.hcint |= NAK; Step::Wait }
            Err(Handshake::Stall) => {
                let s = (status & !(QTD_ACTIVE | QTD_STS)) | QTD_STS_PKTERR;
                mem.write(qtd_addr, &s.to_le_bytes());
                Self::halt(c, STALL)
            }
            Err(_) => {
                c.errors += 1;
                c.hcint |= XACTERR;
                if c.errors < MAX_ERRORS { return Step::Wait; }
                let s = (status & !(QTD_ACTIVE | QTD_STS)) | QTD_STS_PKTERR;
                mem.write(qtd_addr, &s.to_le_bytes());
                Self::halt(c, XCS_XACT_ERR)
            }
        }
    }
}

trait IntoResult { fn into_result<T>(self, ok: T) -> Result<T, Handshake>; }
impl IntoResult for Handshake {
    fn into_result<T>(self, ok: T) -> Result<T, Handshake> { if self == Handshake::Ack { Ok(ok) } else { Err(self) } }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::usb::{ControlPipe, Requests, Setup};

    struct Mem(Vec<u8>);
    impl DmaMem for Mem {
        fn read(&mut self, addr: u32, buf: &mut [u8]) -> bool { let a = addr as usize; buf.copy_from_slice(&self.0[a..a + buf.len()]); true }
        fn write(&mut self, addr: u32, data: &[u8]) -> bool { let a = addr as usize; self.0[a..a + data.len()].copy_from_slice(data); true }
    }

    /// A device with a 18-byte device descriptor and a bulk IN endpoint 1 that has `queue`.
    struct Dev { pipe: ControlPipe, queue: Vec<Vec<u8>>, out: Vec<u8>, attached: bool, resets: u32 }
    struct Desc;
    impl Requests for Desc {
        fn descriptor(&self, kind: u8, _i: u8, _l: u16) -> Option<Vec<u8>> { (kind == 1).then(|| (0..18).collect()) }
        fn set_configuration(&mut self, _v: u8) -> bool { true }
    }
    impl UsbPort for Dev {
        fn attached(&self) -> bool { self.attached }
        fn reset_begin(&mut self) { self.resets += 1; self.pipe.reset(); }
        fn reset_end(&mut self) {}
        fn sof(&mut self, _f: u16) {}
        fn idle(&mut self) {}
        fn setup(&mut self, addr: u8, p: [u8; 8]) -> Handshake { if !self.pipe.addressed(addr) { return Handshake::Timeout; } let _ = Setup::parse(&p); self.pipe.setup(p, &mut Desc) }
        fn out(&mut self, addr: u8, ep: u8, d: &[u8]) -> Handshake {
            if !self.pipe.addressed(addr) { return Handshake::Timeout; }
            if ep == 0 { self.pipe.out(d, &mut Desc) } else { self.out.extend_from_slice(d); Handshake::Ack }
        }
        fn input(&mut self, addr: u8, ep: u8) -> Result<Vec<u8>, Handshake> {
            if !self.pipe.addressed(addr) { return Err(Handshake::Timeout); }
            if ep == 0 { return self.pipe.input(); }
            if self.queue.is_empty() { Err(Handshake::Nak) } else { Ok(self.queue.remove(0)) }
        }
    }
    fn dev() -> Dev { Dev { pipe: ControlPipe::new(64), queue: Vec::new(), out: Vec::new(), attached: true, resets: 0 } }

    fn qtd(mem: &mut Mem, at: u32, status: u32, buf: u32) { mem.write(at, &status.to_le_bytes()); mem.write(at + 4, &buf.to_le_bytes()); }
    fn status(mem: &mut Mem, at: u32) -> u32 { let mut b = [0; 4]; mem.read(at, &mut b); u32::from_le_bytes(b) }

    /// A port with the device attached, reset and enabled, as hcd_dwc leaves it.
    fn enabled(d: &mut Dev, mem: &mut Mem) -> HostPort {
        let mut h = HostPort::default();
        h.write(0x440, PRTPWR);
        h.frame(mem, Some(d), 0, false);
        assert_eq!(h.hprt & (PRTCONNSTS | PRTCONNDET), PRTCONNSTS | PRTCONNDET, "connection detected");
        h.write(0x440, PRTPWR | PRTCONNDET);
        assert_eq!(h.hprt & HPRT_INTS, 0);
        h.write(0x440, PRTPWR | PRTRST);
        h.frame(mem, Some(d), 1000, false);
        h.write(0x440, PRTPWR);
        assert_eq!(h.hprt & (PRTENA | PRTENCHNG | (3 << 17)), PRTENA | PRTENCHNG | SPD_FULL, "enabled at full speed");
        h.write(0x440, PRTPWR | PRTENCHNG);
        assert_eq!(d.resets, 1);
        h
    }

    #[test]
    fn a_control_transfer_runs_stage_by_stage_from_its_qtd_list() {
        let mut mem = Mem(vec![0; 0x2000]);
        let mut d = dev();
        let mut h = enabled(&mut d, &mut mem);
        // hcd_dwc _buffer_fill_ctrl: setup, IN data (64 bytes room), OUT status; each halts
        mem.write(0x1000, &[0x80, 6, 0, 1, 0, 0, 18, 0]);
        qtd(&mut mem, 0x200, QTD_ACTIVE | QTD_SETUP | QTD_IOC | QTD_EOL | 8, 0x1000);
        qtd(&mut mem, 0x208, QTD_ACTIVE | QTD_IOC | QTD_EOL | 64, 0x1008);
        qtd(&mut mem, 0x210, QTD_ACTIVE | QTD_IOC | QTD_EOL, 0);
        h.write(0x50c, XFERCOMPL | CHHLTD | BNAINTR);
        h.write(0x418, 1);
        h.write(0x510, 2 << 8 | 0xff);                              // NTD = 2
        h.write(0x500, 64);                                          // MPS 64, EP0 OUT, control, address 0
        h.write(0x514, 0x200);
        h.write(0x500, 64 | CHENA);
        h.frame(&mut mem, Some(&mut d), 2000, false);
        assert_eq!(h.haint(), 1);
        assert_eq!(h.read(0x508), Some(XFERCOMPL | CHHLTD | ACK));
        assert_eq!((h.read(0x514).unwrap() >> 3) & 0x3f, 1, "CTD moved past the setup qTD");
        assert_eq!(status(&mut mem, 0x200) & QTD_ACTIVE, 0);
        // the data stage: IN, DATA1, from CTD 1
        h.write(0x508, u32::MAX);
        h.write(0x510, (PID_DATA1 << PID_SHIFT) | 2 << 8 | 0xff);
        h.write(0x500, 64 | EPDIR_IN);
        h.write(0x514, 0x200 | (1 << 3));
        h.write(0x500, 64 | EPDIR_IN | CHENA);
        h.frame(&mut mem, Some(&mut d), 3000, false);
        assert_eq!(h.read(0x508), Some(XFERCOMPL | CHHLTD | ACK));
        assert_eq!(status(&mut mem, 0x208) & (QTD_ACTIVE | QTD_NBYTES), 64 - 18, "a short packet: 46 bytes left");
        assert_eq!(&mem.0[0x1008..0x101a], (0..18).collect::<Vec<u8>>().as_slice());
        // the status stage: OUT, zero length
        h.write(0x508, u32::MAX);
        h.write(0x500, 64);
        h.write(0x514, 0x200 | (2 << 3));
        h.write(0x500, 64 | CHENA);
        h.frame(&mut mem, Some(&mut d), 4000, false);
        assert_eq!(h.read(0x508), Some(XFERCOMPL | CHHLTD | ACK));
        assert_eq!((h.read(0x514).unwrap() >> 3) & 0x3f, 0, "CTD wrapped");
    }

    #[test]
    fn bulk_in_waits_on_naks_and_ends_with_a_short_packet() {
        let mut mem = Mem(vec![0; 0x2000]);
        let mut d = dev();
        let mut h = enabled(&mut d, &mut mem);
        d.pipe.address = 1;
        qtd(&mut mem, 0x400, QTD_ACTIVE | QTD_IOC | QTD_EOL | 256, 0x800);
        h.write(0x52c, XFERCOMPL | CHHLTD | BNAINTR);
        h.write(0x530, 0xff);
        h.write(0x520, 64 | (1 << 11) | EPDIR_IN | (2 << 18) | (1 << 22));
        h.write(0x534, 0x400);
        h.write(0x520, 64 | (1 << 11) | EPDIR_IN | (2 << 18) | (1 << 22) | CHENA);
        h.frame(&mut mem, Some(&mut d), 2000, false);
        assert_eq!(h.read(0x528).unwrap() & CHHLTD, 0, "the device NAKs: the qTD stays active");
        assert_ne!(status(&mut mem, 0x400) & QTD_ACTIVE, 0);
        d.queue = vec![vec![1; 64], vec![2; 64], vec![3; 10]];
        h.frame(&mut mem, Some(&mut d), 3000, false);
        assert_ne!(h.read(0x528).unwrap() & CHHLTD, 0);
        assert_eq!(status(&mut mem, 0x400) & (QTD_ACTIVE | QTD_NBYTES), 256 - 138);
        assert_eq!(mem.0[0x800 + 137], 3);
    }

    #[test]
    fn a_halt_request_stops_a_waiting_channel_and_bna_has_no_halt() {
        let mut mem = Mem(vec![0; 0x2000]);
        let mut d = dev();
        let mut h = enabled(&mut d, &mut mem);
        h.write(0x500, 64 | EPDIR_IN | (2 << 18) | CHENA);
        h.frame(&mut mem, Some(&mut d), 2000, false);
        assert_eq!(h.read(0x508), Some(BNAINTR), "an inactive qTD: BNA without CHHLTD");
        assert_eq!(h.read(0x500).unwrap() & CHENA, 0);
        qtd(&mut mem, 0, QTD_ACTIVE | QTD_EOL | 64, 0x800);
        h.write(0x508, u32::MAX);
        h.write(0x500, 64 | (1 << 11) | EPDIR_IN | (2 << 18) | CHENA);
        h.frame(&mut mem, Some(&mut d), 3000, false);
        assert_eq!(h.read(0x508).unwrap() & CHHLTD, 0);
        let v = h.read(0x500).unwrap();
        h.write(0x500, v | CHDIS);
        assert_eq!(h.read(0x508).unwrap() & CHHLTD, CHHLTD);
        assert_eq!(h.read(0x500).unwrap() & (CHENA | CHDIS), 0);
        h.write(0x508, u32::MAX);
        h.write(0x500, h.read(0x500).unwrap() | CHDIS);
        assert_eq!(h.read(0x508), Some(0), "disabling a halted channel does nothing");
    }

    #[test]
    fn interrupt_channels_run_in_the_frames_the_list_schedules() {
        let mut mem = Mem(vec![0; 0x2000]);
        let mut d = dev();
        let mut h = enabled(&mut d, &mut mem);
        d.pipe.address = 1;
        // an 8-entry frame list at 0x1000 with channel 2 in every other frame
        for i in 0..8u32 { mem.write(0x1000 + 4 * i, &(if i % 2 == 0 { 1u32 << 2 } else { 0 }).to_le_bytes()); }
        h.write(0x41c, 0x1000);
        h.write(0x400, PERSCHEDENA);
        qtd(&mut mem, 0x600, QTD_ACTIVE | QTD_IOC | QTD_EOL | 16, 0x900);
        h.write(0x550, 0xff);
        h.write(0x554, 0x600);
        h.write(0x540, 16 | (1 << 11) | EPDIR_IN | (3 << 18) | (1 << 22) | CHENA);
        d.queue = vec![vec![1, 0, 0, 0, 0, 0, 0, 0]];
        let mut frames = 0;
        while h.read(0x548).unwrap() & CHHLTD == 0 { frames += 1; h.frame(&mut mem, Some(&mut d), 2000 + frames * 1000, false); assert!(frames < 4); }
        assert_eq!(h.frame % 2, 0, "served in an even frame");
        assert_eq!(status(&mut mem, 0x600) & QTD_NBYTES, 8);
    }

    #[test]
    fn power_off_and_unplugging_disconnect() {
        let mut mem = Mem(vec![0; 0x100]);
        let mut d = dev();
        let mut h = enabled(&mut d, &mut mem);
        d.attached = false;
        h.frame(&mut mem, Some(&mut d), 2000, false);
        assert!(h.disconnected);
        assert_eq!(h.hprt & (PRTCONNSTS | PRTENA), 0);
        h.disconnected = false;
        d.attached = true;
        h.frame(&mut mem, Some(&mut d), 3000, false);
        assert_ne!(h.hprt & PRTCONNDET, 0);
        h.write(0x440, 0);
        assert!(h.disconnected, "port power off");
    }
}
