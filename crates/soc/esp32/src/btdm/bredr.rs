//! The BR/EDR half of the core: the frames the link driver (`r_ld_*`, ESP-IDF's `libbtdm_app`
//! patches of it) programs into the event table, run on the world's air (`world::bt::BtAir`).
//!
//! The event table is the BLE half's (16 entries at EM 0, indexed by the native slot):
//! `r_ld_fm_prog_push` writes an entry with mode 1 in bits 3..0 and the control structure's EM
//! offset in the second halfword, the control structures being 102 bytes from EM 0x1DEE (index
//! 0..6 the ACL links, 7 inquiry, 8 inquiry scan, the order of RivieraWaves' `em_map_bt.h`).
//! Their fields are those of RivieraWaves' BT core register headers (`reg_em_bt_cs.h`,
//! `em_map_bt.h` of the BT 5 core in [PTN101x](https://github.com/CcrealB/PTN101x/tree/76cf7ce67cdf1fb9c81ca6d8be38d79d1edd544d/rw_ble/Src/ip/bt)),
//! placed where the ESP32's 8.0 core keeps them, read off the code that writes and reads them
//! (`ld_pscan_em_init` 0x4003e5e8, `ld_pscan_frm_cbk` 0x4003ebe4, `ld_iscan_frm_cbk` 0x4003b76c):
//!
//! | CS+   | field | |
//! |-------|-------|---|
//! | 0x00 | FRCNTL | format in 4..0 (2 master, 3 slave connect, 4 page, 5 page scan, 7 slave page response, 8 inquiry, 9 inquiry scan) |
//! | 0x02 | BITOFF | where the master's slots begin in the native slot, µs (`ld_pscan_frm_cbk`: RXBIT - 68) |
//! | 0x04, 0x06 | CLKOFF0/1 | the master's slot count minus the native one |
//! | 0x08 | LINKCNTL | LT_ADDR in 10..8, link label in 4..0 |
//! | 0x0a | BDADDR | the access code's address (the device's own, or the GIAC's LAP) |
//! | 0x18 | TXRXCNTL | bit 3: an EIR packet follows the FHS |
//! | 0x1a | WINCNTL | the receive window, slots with bit 15 (`ld_iscan_evt_start_cbk` writes 0x8000 | window) |
//! | 0x1c | TXDESCPTR | the transmit descriptor |
//! | 0x52, 0x54 | RXCLKN0/1 | the native slot of the last sync word received |
//! | 0x56 | RXBIT | µs into that slot (9..0), FRRXOK in 15 |
//! | 0x60 | ACLRXSTAT | RXID 13 (`ld_iscan_frm_cbk` tests it) |
//!
//! The ARQ state of a link (the sequence bits, the acknowledgement owed and awaited; the 10.x
//! core's ACLTXSTAT and ACLRXSTAT) is kept by the model: no code of the ROM or the library reads
//! it, and the 8.0 core's place for it is not known (`r_ld_acl_start` writes 0x3000 to CS+0x5E).
//!
//! Receive descriptors are 14 bytes (a ring of four from EM 0x2382, CURRENTRXDESCPTR at +0x2c
//! the next one): +0 RXDONE 15 and the next pointer, +2 the link label in 15..11 and the error
//! bits, +4 the packet header (SEQN 9, ARQN 8, FLOW 7, type 6..3, LT_ADDR 2..0), +6 the payload
//! header (length 12..3, FLOW 2, LLID 1..0), +8 RSSI and channel, +10 the ACL buffer, +12 the LMP
//! buffer. Transmit descriptors are 10 bytes: +0 TXDONE 15 and the next pointer, +2 the packet
//! header, +4 the payload header, +6 the ACL buffer, +8 the LMP buffer (`ld_acl_tx` 0x4002ffdc
//! writes them from EM 0x23BA). Interrupts: bit 1 a packet received when TXRXCNTL's threshold
//! asks for it (`r_ld_fm_rx_isr`), bit 14 the frame's end (`r_ld_fm_frame_isr`, which hands it to the frame's callback).
//!
//! Guesses (the code marks each): the clock interrupt comes once a slot; a frame ends (its
//! interrupt) on the slot boundary after its last packet; a slave listens BITOFF µs into its
//! native slot, the receive window centred there; the core fills the native clock into the
//! inquiry response's FHS; an event table entry is taken when its frame starts and marked
//! skipped (SKET) when the radio is busy; the RX interrupt follows TXRXCNTL's RXTHR as on
//! RivieraWaves' 10.x core. The ESP32 as a BR/EDR master (inquiry, page, SSP, sniff, SCO) is not
//! modelled.

use super::*;
use world::bt::{Packet, FHS, NULL, POLL, SLOT_US};

/// BR/EDR interrupt bits (`r_rwbt_isr`): 1 RX (`r_ld_fm_rx_isr`), 14 end of frame
/// (`r_ld_fm_frame_isr`).
pub const BT_RX: u32 = 1 << 1;
pub const BT_FRAME: u32 = 1 << 14;
/// An event table entry the core could not run (`r_ld_fm_sket_isr`, bit 17).
pub const BT_SKET: u32 = 1 << 17;
/// The skipped entry's time in half slots, which `r_ld_fm_sket_isr` reads (bits 31..28 zero,
/// shifted right by one the slot `r_ld_fm_prog_push` gave).
const BT_SKETCLKN: u32 = 0x0bc;
/// The receive descriptor pointer (CURRENTRXDESCPTR), which `ld_acl_frm_isr` compares with its own.
pub(super) const BT_RXDESCPTR: u32 = 0x02c;
/// A receiver takes a packet's time when its access code is in: 68 µs after the first bit
/// (`ld_pscan_frm_cbk` takes 68 from RXBIT to find the packet's start).
const SYNC_US: u64 = 68;

const CS_FRCNTL: usize = 0x00;
const CS_BITOFF: usize = 0x02;
const CS_LINKCNTL: usize = 0x08;
const CS_BDADDR: usize = 0x0a;
const CS_TXRXCNTL: usize = 0x18;
const CS_WINCNTL: usize = 0x1a;
const CS_TXDESCPTR: usize = 0x1c;
const CS_RXCLKN0: usize = 0x52;
const CS_RXCLKN1: usize = 0x54;
const CS_RXBIT: usize = 0x56;
const CS_ACLRXSTAT: usize = 0x60;
const RX_ID: u16 = 1 << 13;

/// A link's ARQ state (BB:7.6): SEQN of the last data packet sent and whether it waits for its
/// acknowledgement; SEQN of the last one received and the ARQN owed. The first data packet each
/// way has SEQN 1 (BB:7.6.2), so both last ones start 0.
#[derive(Default, Clone, Copy, emu_snap::Snap)]
pub(super) struct Arq { tx_seqn: bool, waitack: bool, rx_seqn: bool, rx_ack: bool }

/// What a BR/EDR frame does next.
#[derive(emu_snap::Snap)]
pub(super) enum BtStage {
    /// an inquiry's ID ends at `due`: the FHS answers a slot after it began
    InquiryId { id_us: u64 },
    /// the FHS (and EIR) are sent at `due`
    InquiryResponse,
    /// a page reached the device: the master's FHS is in at `due`
    PageFhs { hit_fhs: Vec<u8>, fhs_us: u64, rssi: i8 },
    /// the master's packet is in at `due`
    Rx { packet: Packet, start_us: u64, rssi: i8 },
    /// the device answers at `due`
    Tx,
    /// the frame is over at `due`
    End,
}

/// The first native slot boundary at or after `us`.
fn boundary(us: u64) -> u64 { us.div_ceil(SLOT_US) * SLOT_US }
fn put(em: &mut [u8], off: usize, v: u16) { em[off..off + 2].copy_from_slice(&v.to_le_bytes()); }
fn cycles(us: u64) -> u64 { us * (crate::periph::CPU_HZ / 1_000_000) }

impl BtCore {
    /// A slot began while the radio was busy with another event: a BR/EDR entry for it is
    /// skipped (its status set, **guess**: software never reads it), its time goes to SKETCLKN and
    /// the skipped-event interrupt rises, so the link driver drops its frame.
    pub(super) fn bt_skip(&mut self, slot: u64, em: &mut [u8]) {
        let et = (slot as usize & 15) * 4;
        let ctl = half(em, et);
        if ctl & 7 != 1 || (ctl >> 3) & 7 != 0 { return; }
        put(em, et, (ctl & !0x38) | 0x18);
        self.ram.write(BT_SKETCLKN, ((slot << 1) & 0x0fff_ffff) as u32);
        let s = self.state.as_mut().unwrap();
        s.bt_raw |= BT_SKET;
        if s.air_log { eprintln!("[bt] hus={} slot {slot}: frame skipped, the radio is busy", s.cycles / HUS_CYCLES); }
    }

    /// The receive window of a frame: WINCNTL in µs, or slots with bit 15.
    fn bt_window_us(em: &[u8], cs: usize) -> u64 {
        let w = half(em, cs + CS_WINCNTL);
        if w & 0x8000 != 0 { u64::from(w & 0x1fff) * SLOT_US } else { u64::from(w & 0x1fff) }
    }

    /// A frame begins at native slot `slot` from its control structure at `cs`.
    pub(super) fn bt_frame(&mut self, slot: u64, cs: usize, em: &mut [u8], air: &mut dyn Air) -> (BtStage, u64) {
        let s = self.state.as_ref().unwrap();
        let (now, log) = (s.cycles, s.air_log);
        let start_us = slot * SLOT_US;
        let format = half(em, cs + CS_FRCNTL) & 0x1f;
        // the frame's receive status starts afresh
        let rxbit = half(em, cs + CS_RXBIT);
        put(em, cs + CS_RXBIT, rxbit & !0x8000);
        let rxstat = half(em, cs + CS_ACLRXSTAT);
        put(em, cs + CS_ACLRXSTAT, rxstat & !RX_ID);
        let window = Self::bt_window_us(em, cs);
        let end = |us: u64| (BtStage::End, cycles(us).max(now));
        match format {
            // inquiry scan (FRCNTL 9, "inquiry response"): an ID with the access code of the LAP in BDADDR
            9 => {
                let lap = u32::from(em[cs + CS_BDADDR]) | u32::from(em[cs + CS_BDADDR + 1]) << 8 | u32::from(em[cs + CS_BDADDR + 2]) << 16;
                if log { eprintln!("[bt] hus={} inquiry scan lap={lap:06x} window={window} us", now / HUS_CYCLES); }
                match air.bt_inquiry_scan(lap, start_us, start_us + window) {
                    Some(id_us) => (BtStage::InquiryId { id_us }, cycles(id_us + SYNC_US)),
                    None => end(start_us + window),
                }
            }
            // page scan (FRCNTL 5): an ID with the device's own access code
            5 => {
                let mut addr = [0u8; 6];
                addr.copy_from_slice(&em[cs + CS_BDADDR..cs + CS_BDADDR + 6]);
                if log { eprintln!("[bt] hus={} page scan window={window} us", now / HUS_CYCLES); }
                match air.bt_page_scan(&addr, start_us, start_us + window) {
                    Some(hit) => (BtStage::PageFhs { hit_fhs: hit.fhs.to_vec(), fhs_us: hit.fhs_us, rssi: hit.rssi_dbm },
                        cycles(hit.fhs_us + world::bt::airtime_us(FHS, 18))),
                    None => end(start_us + window),
                }
            }
            // a slave's frame (FRCNTL 3, or 7 while the master's first POLL is awaited): the
            // master's packet at its slot, BITOFF µs into the native slot (**guess**: the receive
            // window is centred on it)
            3 | 7 => {
                let expected = start_us + u64::from(half(em, cs + CS_BITOFF) & 0x3ff);
                let half_window = (window / 2).max(20);
                let from = expected.saturating_sub(half_window);
                if log { eprintln!("[bt] hus={} slave frame format {format} rx {from}..{} us", now / HUS_CYCLES, expected + half_window); }
                match air.bt_acl_rx(from, expected + half_window) {
                    Some((t, packet, rssi)) => {
                        let due = cycles(t + world::bt::airtime_us(packet.ptype, packet.payload.len()));
                        (BtStage::Rx { packet, start_us: t, rssi }, due)
                    }
                    None => end(boundary(expected + half_window).max((slot + 2) * SLOT_US)),
                }
            }
            _ => {
                if log {
                    let bytes: Vec<String> = em[cs..cs + 102].chunks(2).map(|c| format!("{:04x}", u16::from_le_bytes([c[0], c[1]]))).collect();
                    eprintln!("[bt] frame format {format} not modelled: CS {cs:#x}: {}", bytes.join(" "));
                }
                end(start_us + window.max(SLOT_US))
            }
        }
    }

    /// The next step of a BR/EDR frame, due now; returns the step after it.
    pub(super) fn bt_step(&mut self, stage: BtStage, cs: usize, em: &mut [u8], air: &mut dyn Air) -> (BtStage, u64) {
        let s = self.state.as_mut().unwrap();
        let now = s.cycles;
        let now_us = now / cycles(1);
        let log = s.air_log;
        match stage {
            BtStage::InquiryId { id_us } => {
                // the core says it heard an ID (FRRXOK, RXID) and answers 625 µs after it began
                put(em, cs + CS_RXBIT, (((id_us + SYNC_US) % SLOT_US) as u16) | 0x8000);
                let v = half(em, cs + CS_ACLRXSTAT);
                put(em, cs + CS_ACLRXSTAT, v | RX_ID);
                (BtStage::InquiryResponse, cycles(id_us + SLOT_US))
            }
            BtStage::InquiryResponse => {
                // the FHS from the descriptor at TXDESCPTR (its LMP buffer), with the native clock
                // filled in (**guess**: the core writes CLK27-2 of the slot it sends in); the EIR
                // packet from the next descriptor's ACL buffer when TXRXCNTL asks for it
                let d = usize::from(half(em, cs + CS_TXDESCPTR) & 0x3fff);
                let mut fhs = [0u8; 18];
                if d != 0 && d + 10 <= em.len() {
                    let b = usize::from(half(em, d + 8));
                    if b + 18 <= em.len() { fhs.copy_from_slice(&em[b..b + 18]); }
                }
                if let Some(mut f) = world::bt::Fhs::unpack(&fhs) {
                    f.clk27_2 = ((self.clkn() >> 2) & 0x3ff_ffff) as u32;
                    f.lt_addr = 0;
                    let packed = f.pack();
                    // the parity bits (0..33) stay as software put them
                    fhs[4] = (fhs[4] & 0x03) | (packed[4] & 0xfc);
                    fhs[5..].copy_from_slice(&packed[5..]);
                }
                let mut eir = None;
                if half(em, cs + CS_TXRXCNTL) & 0x08 != 0 && d != 0 {
                    let n = usize::from(half(em, d) & 0x3fff);
                    if n != 0 && n + 10 <= em.len() {
                        let len = usize::from(half(em, n + 4) >> 3 & 0x3ff);
                        let b = usize::from(half(em, n + 6));
                        eir = em.get(b..b + len).map(|e| e.to_vec());
                    }
                }
                if log { eprintln!("[bt] hus={} inquiry response FHS {}{}", now / HUS_CYCLES, world::bt::hex(&fhs), eir.as_ref().map_or(String::new(), |e| format!(" EIR {}", world::bt::hex(e)))); }
                air.bt_inquiry_response(&fhs, eir.as_deref(), now_us);
                let slots = if eir.is_some() { 3 } else { 1 };
                (BtStage::End, cycles(boundary(now_us + slots * SLOT_US)))
            }
            BtStage::PageFhs { hit_fhs, fhs_us, rssi } => {
                // the master's FHS into a receive descriptor (type FHS, its payload in the LMP
                // buffer), its sync time into RXCLKN/RXBIT; the core answers with its ID a slot
                // after the FHS began (BB:8.3.3) and the frame ends
                let header = u16::from(FHS) << 3;
                let label = half(em, cs + CS_LINKCNTL) & 0x1f;
                self.bt_receive(em, cs, label, header, 18 << 3, rssi, &hit_fhs, true);
                self.bt_sync(em, cs, fhs_us);
                self.state.as_mut().unwrap().bt_arq.insert(cs, Arq::default());
                if log { eprintln!("[bt] hus={} page: FHS from the master {}", now / HUS_CYCLES, world::bt::hex(&hit_fhs)); }
                (BtStage::End, cycles(boundary(fhs_us + SLOT_US + SYNC_US)))
            }
            BtStage::Rx { packet, start_us, rssi } => {
                let own_lt = (half(em, cs + CS_LINKCNTL) >> 8 & 7) as u8;
                if log { eprintln!("[bt] hus={} rx {}", now / HUS_CYCLES, packet.describe()); }
                if packet.lt_addr != own_lt { return (BtStage::End, now); }
                self.bt_sync(em, cs, start_us);
                let reply = self.bt_acl_rx(em, cs, &packet, rssi);
                // the slave answers in the slot after the master's packet (BB:8.6), a NULL if it
                // has nothing; a NULL from the master needs no answer
                if reply { (BtStage::Tx, cycles(start_us + world::bt::slots(packet.ptype) * SLOT_US)) } else { (BtStage::End, cycles(boundary(now_us))) }
            }
            BtStage::Tx => {
                let packet = self.bt_tx_packet(em, cs);
                if log { eprintln!("[bt] hus={} tx {}", now / HUS_CYCLES, packet.describe()); }
                air.bt_acl_tx(&packet, now_us);
                // the frame closes at the end of its last slot (**guess**: the frame interrupt
                // comes at the slot boundary after the answer, where `ld_acl_resched` reads the
                // clock to program the next frame but one)
                (BtStage::End, cycles(boundary(now_us + world::bt::airtime_us(packet.ptype, packet.payload.len()))))
            }
            BtStage::End => (BtStage::End, now),
        }
    }

    /// The sync word of a packet that began at `start_us`: the native slot (RXCLKN0/1) and the
    /// µs into it (RXBIT) with FRRXOK.
    fn bt_sync(&self, em: &mut [u8], cs: usize, start_us: u64) {
        let sync = start_us + SYNC_US;
        let slot = (sync / SLOT_US) as u32 & 0x0fff_ffff;
        put(em, cs + CS_RXCLKN0, slot as u16);
        put(em, cs + CS_RXCLKN1, (slot >> 16) as u16);
        put(em, cs + CS_RXBIT, (sync % SLOT_US) as u16 | 0x8000);
    }

    /// A received packet into the descriptor at CURRENTRXDESCPTR, which then moves to the next
    /// one; the RX interrupt. Returns false when no descriptor was free.
    fn bt_receive(&mut self, em: &mut [u8], cs: usize, label: u16, header: u16, pheader: u16, rssi: i8, payload: &[u8], lmp: bool) -> bool {
        let d = (self.ram.read(BT_RXDESCPTR) & 0x3fff) as usize;
        if d == 0 || d + 14 > em.len() || half(em, d) & 0x8000 != 0 { return false; }
        let buf = usize::from(half(em, d + if lmp { 12 } else { 10 }));
        if !payload.is_empty() {
            if buf == 0 || buf + payload.len() > em.len() { return false; }
            em[buf..buf + payload.len()].copy_from_slice(payload);
        }
        put(em, d + 2, label << 11);
        put(em, d + 4, header);
        put(em, d + 6, pheader);
        put(em, d + 8, u16::from(rssi as u8));
        let next = half(em, d);
        put(em, d, next | 0x8000);
        self.ram.write(BT_RXDESCPTR, u32::from(next & 0x3fff));
        // the RX interrupt only when the frame's TXRXCNTL asks for one (RXTHR, bits 15..13, as
        // the 10.x core has it, **guess**): the ROM's `ld_pscan_frm_cbk` asserts on an RX callback
        // ("ld_pscan.c line 791"), and the scans and links ESP-IDF programs leave it 0
        if half(em, cs + CS_TXRXCNTL) >> 13 != 0 { self.state.as_mut().unwrap().bt_raw |= BT_RX; }
        true
    }

    /// The master's packet at a slave (BB:7.6, the ARQ scheme): its ARQN acknowledges the
    /// device's packet waiting for it (TXDONE, TXDESCPTR to the next); a new CRC packet (its SEQN
    /// not the last one's) goes into a receive descriptor, one sent again is stored with
    /// RXSEQERR (bit 4) for software to drop; POLL and NULL too, without payload. Returns whether
    /// the device answers.
    fn bt_acl_rx(&mut self, em: &mut [u8], cs: usize, p: &Packet, rssi: i8) -> bool {
        let mut arq = self.state.as_ref().unwrap().bt_arq.get(&cs).copied().unwrap_or_default();
        if arq.waitack && p.arqn {
            let d = usize::from(half(em, cs + CS_TXDESCPTR) & 0x3fff);
            if d != 0 && d + 10 <= em.len() {
                let link = half(em, d);
                put(em, d, link | 0x8000);
                put(em, cs + CS_TXDESCPTR, link & 0x3fff);
            }
            arq.waitack = false;
        }
        let crc = !matches!(p.ptype, NULL | POLL);
        let mut status = 0;
        if crc {
            if p.seqn == arq.rx_seqn { status |= 1 << 4; } else { arq.rx_seqn = p.seqn; }
            arq.rx_ack = true;
        }
        self.state.as_mut().unwrap().bt_arq.insert(cs, arq);
        let header = u16::from(p.seqn) << 9 | u16::from(p.arqn) << 8 | u16::from(p.flow) << 7 | u16::from(p.ptype) << 3 | u16::from(p.lt_addr);
        let pheader = if crc { (p.payload.len() as u16) << 3 | u16::from(p.pflow) << 2 | u16::from(p.llid) } else { 0 };
        let label = half(em, cs + CS_LINKCNTL) & 0x1f;
        let lmp = p.llid == world::bt::LLID_LMP;
        let payload: &[u8] = if crc && status == 0 { &p.payload } else { &[] };
        if self.bt_receive(em, cs, label, header, pheader, rssi, payload, lmp) && status != 0 {
            // the error bits of the descriptor just written
            let d = self.bt_last_rx_desc(em);
            if let Some(d) = d { let v = half(em, d + 2); put(em, d + 2, v | status); }
        }
        p.ptype != NULL
    }
    /// The descriptor `bt_receive` filled last: the one whose link is CURRENTRXDESCPTR.
    fn bt_last_rx_desc(&self, em: &[u8]) -> Option<usize> {
        let cur = (self.ram.read(BT_RXDESCPTR) & 0x3fff) as usize;
        (0..4).map(|i| 0x2382 + 14 * i).find(|&d| d + 14 <= em.len() && usize::from(half(em, d) & 0x3fff) == cur && half(em, d) & 0x8000 != 0)
    }

    /// The device's answer: the descriptor at TXDESCPTR unless it is done (its header's type,
    /// LT_ADDR, the payload header and the buffer: the LMP one for LLID 3, else the ACL one), else
    /// a NULL. A data packet sent for the first time takes the next SEQN and waits for its
    /// acknowledgement (WAITACK); one sent again keeps its SEQN. ARQN acknowledges the master's
    /// last CRC packet.
    fn bt_tx_packet(&mut self, em: &mut [u8], cs: usize) -> Packet {
        let lt = (half(em, cs + CS_LINKCNTL) >> 8 & 7) as u8;
        let mut arq = self.state.as_ref().unwrap().bt_arq.get(&cs).copied().unwrap_or_default();
        let d = usize::from(half(em, cs + CS_TXDESCPTR) & 0x3fff);
        let null = Packet { lt_addr: lt, ptype: NULL, flow: true, arqn: arq.rx_ack, seqn: arq.tx_seqn, llid: 0, pflow: true, payload: Vec::new() };
        if d == 0 || d + 10 > em.len() || half(em, d) & 0x8000 != 0 { return null; }
        let (header, pheader) = (half(em, d + 2), half(em, d + 4));
        let ptype = (header >> 3 & 15) as u8;
        if matches!(ptype, NULL | POLL) { return Packet { ptype, ..null }; }
        let llid = (pheader & 3) as u8;
        let len = usize::from(pheader >> 3 & 0x3ff);
        let buf = usize::from(half(em, d + if llid == world::bt::LLID_LMP { 8 } else { 6 }));
        let payload = em.get(buf..buf + len).map(|b| b.to_vec()).unwrap_or_default();
        if !arq.waitack { arq.tx_seqn = !arq.tx_seqn; arq.waitack = true; }
        self.state.as_mut().unwrap().bt_arq.insert(cs, arq);
        Packet { lt_addr: lt, ptype, flow: true, arqn: arq.rx_ack, seqn: arq.tx_seqn, llid, pflow: pheader & 4 != 0, payload }
    }
}
