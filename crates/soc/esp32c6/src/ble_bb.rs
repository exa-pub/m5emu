//! The Bluetooth LE baseband of the ESP32-C6 and ESP32-C5 (the modem's block at 0x600A_1000),
//! as far as Espressif's closed controller drives it. There is no register documentation;
//! everything here was read off the controller's object files in ESP-IDF v5.5's
//! `esp32c6-bt-lib/esp32c6/libble_app.a` and `esp32c5-bt-lib/libble_app.a` (the functions named
//! below are the same on both chips; `r_ble_phy_isr`, `r_ble_lll_sched_run`, `r_ble_phy_init`
//! compared instruction by instruction) and checked against ESP-IDF v5.5's `bleprph` and this
//! repository's `ble_scan` example running on both. The controller links the whole lower link
//! layer into the application (no `r_ble_*` code of the mask ROM is used).
//!
//! **The scheduler.** The lower link layer keeps a time-ordered list of 72-byte schedule items
//! in SRAM (`r_ble_lll_sched_insert_forcibly`), linked through bits 19:0 of +0; every pointer the
//! hardware follows is 20 bits, completed by the base software writes to +0x844 (0x4080_0000,
//! `r_ble_phy_init_registers`). An item: +4 its link state, +8 and +12 its start and end in µs
//! of the block's clock (+0x924; 0 at +12: open-ended), +16 bits 29:28 and 31:30 the transmit
//! and receive rates (0 LE 1M, 1 LE 2M), +20 bits 14:8 the RF channel in MHz above 2402
//! (`r_ble_phy_chan_to_freq`), +28 bits 15:0 a connection event's receive window, +32 the state
//! machine it belongs to, +40 its status (bit 13 set by software at insertion, cleared when the
//! item ran: `r_ble_lll_recycle_sch_in_task`). Software writes the first item to +0x8FC and 1
//! to +0x28 when the scheduler is idle (`r_ble_lll_sched_insertion_end`, `r_ble_lll_sched_run`);
//! +0x2C stops it (`r_ble_phy_disable` then spins on +0x900 bit 31). +0x900 is the scheduler's
//! state: bit 31 running, bit 29 an item on the air, bits 19:0 the current item; +0x904 the next
//! one (`r_ble_lll_sched_update_cur_entry`); software swaps the item the hardware points at
//! with its list's root when it recycles it, so the hardware follows the executed item's link
//! to the next one (`r_ble_lll_sched_pop_executed_sch`). +0x90C bit 31 with an item is
//! software's lock, bit 30 the hardware's busy flag it waits on (never set here).
//!
//! **Interrupts** (source 4, `r_ble_phy_init` allocates it for `r_ble_phy_isr`): enable, clear
//! and status registers at +0x304/+0x308/+0x30C and +0x314/+0x318/+0x31C, raw status read at
//! +0x300/+0x310 (**guess**). ST1 bit 3 ends an item: the ISR recycles it, and with +0x900 bit
//! 31 clear zeroes +0x8FC and looks for items left. ST0 bits 15, 21, 27, 28 and ST1 bits 7 and
//! 8 (restore, skipped item, per-packet buffer recycling, two asserts) are never raised.
//!
//! **Link state** (120 bytes, `r_ble_lll_adv_reset_link_state`, `_scan_`, `_conn_`): +0 the
//! transmit cursor and +8 the receive cursor, each the `+4` of a 16-byte buffer header (+4 the
//! next header's `+4`, +8 the data buffer), with +20 bits 26 and 27 telling whether the cursor's
//! header is still to be sent or filled (see `receive`, `tx_next`), +48 the access address, +36
//! the CRC initialisation value, +28 bits 29:28 the own address's kind. Transmit buffers hold
//! the PDU from +16, receive buffers from +28 (`r_ble_lll_adv_txbuf_pdu_info_get`,
//! `r_ble_lll_rxpdu_copy`).
//!
//! What an item does follows from its link state and buffers, as a link layer would: an
//! advertising channel access address with an advertising PDU at the transmit cursor
//! advertises, without one it scans; any other access address is a connection event, run as
//! the peripheral. Not modelled: active scanning (SCAN_REQ), initiating and the central role,
//! encryption, LE Coded, the per-packet interrupts, skipped items (an item whose start passed
//! runs late), direct test mode.
use emu_core::ClockDomain;
use esp_periph::{Device, RegRam, WriteEffect};

/// What the baseband reaches outside its registers: memory (its items and buffers live in SRAM)
/// and the world's air.
pub trait BbBus {
    fn bb_read(&mut self, addr: u32, buf: &mut [u8]) -> bool;
    fn bb_write(&mut self, addr: u32, data: &[u8]) -> bool;
    fn bb_air(&mut self) -> &mut dyn world::ble::BleAir;
}

pub const START: u32 = 0x028;
pub const STOP: u32 = 0x02c;
pub const INT_ENA0: u32 = 0x304;
pub const INT_CLR0: u32 = 0x308;
pub const INT_ST0: u32 = 0x30c;
pub const INT_ENA1: u32 = 0x314;
pub const INT_CLR1: u32 = 0x318;
pub const INT_ST1: u32 = 0x31c;
pub const PTR_BASE: u32 = 0x844;
pub const SCHED_HEAD: u32 = 0x8fc;
pub const SCHED_CUR: u32 = 0x900;
pub const SCHED_NEXT: u32 = 0x904;
pub const SCHED_LOCK: u32 = 0x90c;
pub const CLOCK_VALUE: u32 = 0x924;
pub const CLOCK_CTRL: u32 = 0x928;
const CLOCK_LATCH: u32 = 1 << 27;
const ACTIVE: u32 = 1 << 31;
const IN_PROGRESS: u32 = 1 << 29;
const LOCK_BUSY: u32 = 1 << 30;
/// ST1 bit 3: an item ended (**guess** at the meaning; `r_ble_phy_isr` recycles on it)
const ITEM_END: u32 = 1 << 3;

#[derive(Default, emu_snap::Snap)]
pub struct BleBb {
    ram: RegRam,
    ticks: u64,
    ticks_per_us: u64,
    enabled: bool,
    raw: [u32; 2],
    active: bool,
    /// the item executed last (its address), whose link leads to the next
    last: Option<u32>,
    /// the first item after START
    head: Option<u32>,
    /// the item on the air and when it ends (µs)
    current: Option<(u32, u64)>,
    /// when the scheduler next acts (µs)
    due_us: Option<u64>,
    /// the bus should call `service`
    pub pending: bool,
    pub log: bool,
    pub items: u64,
    pub received: u64,
    /// each connection's sequence numbers: (link state, access address, SN, NESN, the header of
    /// the data PDU sent last and not yet acknowledged)
    seq: Vec<(u32, u32, bool, bool, Option<u32>)>,
    pub rx_dropped: u64,
}

impl BleBb {
    pub fn new(ticks_per_us: u64) -> Self { BleBb { ticks_per_us: ticks_per_us.max(1), ..Default::default() } }
    pub fn enabled(&self) -> bool { self.enabled }
    /// Start the block's clock at `ticks` of its clock domain since boot, so that its
    /// microseconds are the world's.
    pub fn enable_at(&mut self, ticks: u64) { if !self.enabled { self.enabled = true; self.ticks = ticks; } }
    pub fn now_us(&self) -> u64 { self.ticks / self.ticks_per_us }
    fn st(&self, g: usize) -> u32 { self.raw[g] & self.ram.read(if g == 0 { INT_ENA0 } else { INT_ENA1 }) }
    fn raise(&mut self, g: usize, bits: u32) { self.raw[g] |= bits; }
    fn base(&self) -> u32 { match self.ram.read(PTR_BASE) { 0 => 0x4080_0000, b => b } }
    fn addr(&self, ptr: u32) -> Option<u32> { (ptr & 0xf_ffff != 0).then(|| self.base() | (ptr & 0xf_ffff)) }

    fn rd32(bus: &mut dyn BbBus, a: u32) -> u32 { let mut b = [0u8; 4]; bus.bb_read(a, &mut b); u32::from_le_bytes(b) }
    fn wr32(bus: &mut dyn BbBus, a: u32, v: u32) { bus.bb_write(a, &v.to_le_bytes()); }

    /// Run the scheduler up to now: start the item that is due, end the one on the air.
    pub fn service(&mut self, bus: &mut dyn BbBus) {
        self.pending = false;
        let now = self.now_us();
        for _ in 0..8 {
            if !self.active { self.due_us = None; return; }
            if let Some((item, end)) = self.current {
                if end > now { self.due_us = Some(end); return; }
                self.end_item(bus, item);
                continue;
            }
            let next = match self.last { Some(p) => self.addr(Self::rd32(bus, p)), None => self.head };
            let Some(item) = next else {
                self.active = false;
                let v = self.ram.read(SCHED_CUR) & !(ACTIVE | IN_PROGRESS);
                self.ram.write(SCHED_CUR, v);
                self.due_us = None;
                return;
            };
            self.ram.write(SCHED_NEXT, item & 0xf_ffff);
            let start = Self::rd32(bus, item + 8);
            let wait = start.wrapping_sub(now as u32) as i32;
            if wait > 0 { self.due_us = Some(now + wait as u64); return; }
            self.start_item(bus, item, now);
        }
    }

    fn start_item(&mut self, bus: &mut dyn BbBus, item: u32, now: u64) {
        let mut it = [0u8; 72];
        bus.bb_read(item, &mut it);
        let w = |o: usize| u32::from_le_bytes(it[o..o + 4].try_into().unwrap());
        let ls = self.addr(w(4));
        let mut l = [0u8; 120];
        if let Some(ls) = ls { bus.bb_read(ls, &mut l); }
        let lw = |o: usize| u32::from_le_bytes(l[o..o + 4].try_into().unwrap());
        let channel = freq_to_chan((w(20) >> 8) & 0x7f);
        self.items += 1;
        if self.log { eprintln!("[ble-bb] t={now} item={item:#x} start={} end={} channel={channel} link={:#x}", w(8), w(12), ls.unwrap_or(0)); }
        self.ram.write(SCHED_CUR, ACTIVE | IN_PROGRESS | (item & 0xf_ffff));
        self.ram.write(SCHED_NEXT, w(0) & 0xf_ffff);
        let mut end = now + 300;
        if let Some(ls) = ls {
            if lw(48) != world::ble::ADV_ACCESS_ADDRESS {
                end = self.connection(bus, &it, ls, &l, channel, now);
            } else {
                let head = self.addr(lw(0)).map(|a| a - 4);
                let head_pdu = head.and_then(|h| self.tx_pdu(bus, h));
                if head_pdu.as_ref().is_some_and(|p| matches!(p[0] & 15, 0 | 1 | 2 | 6 | 7)) {
                    end = self.advertise(bus, &it, ls, &l, head.unwrap(), channel, now);
                } else {
                    // the scan window: link state +44 holds what is left of it in µs (software
                    // lowers it item by item, `r_ble_lll_scan_*`); the item's +12 is only 42 µs
                    // after its start. The next item in the list cuts it short (**guess**).
                    let window = lw(44) as u64;
                    end = now + if window != 0 { window } else { (w(12).wrapping_sub(w(8)) as u64).max(1) };
                    if let Some(n) = self.addr(w(0)) {
                        let left = Self::rd32(bus, n + 8).wrapping_sub(now as u32) as i32;
                        if left > 0 { end = end.min(now + left as u64); }
                    }
                    self.scan(bus, &it, ls, &l, channel, now, end);
                }
            }
        }
        self.current = Some((item, end));
        self.due_us = Some(end);
    }

    /// The PDU in a transmit buffer header's buffer: header (2 bytes) and payload as software
    /// left it (+16 of the buffer, `r_ble_lll_adv_txbuf_pdu_info_get`).
    fn tx_pdu(&self, bus: &mut dyn BbBus, hdr: u32) -> Option<Vec<u8>> {
        let buf = self.addr(Self::rd32(bus, hdr + 8))?;
        let mut ph = [0u8; 2];
        bus.bb_read(buf + 16, &mut ph);
        let mut pdu = vec![0u8; 2 + ph[1] as usize];
        bus.bb_read(buf + 16, &mut pdu);
        Some(pdu)
    }
    fn next_hdr(&self, bus: &mut dyn BbBus, hdr: u32) -> Option<u32> {
        self.addr(Self::rd32(bus, hdr + 4)).map(|a| a - 4).filter(|&n| n != hdr)
    }

    /// The device's own address and whether it is random: the public address registers
    /// (`r_ble_phy_set_dev_address` type 0, +0x80C/+0x810) or the advertising set's random
    /// address in the link state (+52, `r_ble_lll_adv_reset_link_state`, which then sets +28
    /// bits 29:28 to 1).
    fn own_address(&self, l: &[u8]) -> ([u8; 6], bool) {
        let lw = |o: usize| u32::from_le_bytes(l[o..o + 4].try_into().unwrap());
        match (lw(28) >> 28) & 3 {
            0 => {
                let mut a = [0u8; 6];
                a[..4].copy_from_slice(&self.ram.read(0x80c).to_le_bytes());
                a[4..].copy_from_slice(&self.ram.read(0x810).to_le_bytes()[..2]);
                (a, false)
            }
            _ => (l[52..58].try_into().unwrap(), true),
        }
    }

    /// The PDU as it goes on the air: software leaves AdvA out of the buffer and counts it in the
    /// length; the hardware puts the device's address in (and TargetA, when the extended header
    /// asks for it) and sets TxAdd (`ble_single_adv_repack_legacy_buffer` and
    /// `ble_single_adv_fill_adva_in_ext_buffer` do the same in software in the controller's
    /// single-step mode).
    fn air_pdu(&self, raw: &[u8], adv_a: &[u8; 6], random: bool, target: Option<&[u8; 6]>) -> Vec<u8> {
        let mut out = vec![raw[0] & !0x40 | if random { 0x40 } else { 0 }, raw[1]];
        let body = &raw[2..];
        match raw[0] & 15 {
            0 | 1 | 2 | 4 | 6 => { out.extend_from_slice(adv_a); out.extend_from_slice(body); }
            7 | 8 if body.len() >= 2 && body[0] & 0x3f != 0 => {
                out.extend_from_slice(&body[..2]);
                let flags = body[1];
                if flags & 1 != 0 { out.extend_from_slice(adv_a); }
                if flags & 2 != 0 { out.extend_from_slice(target.unwrap_or(&[0; 6])); }
                out.extend_from_slice(&body[2..]);
            }
            _ => out.extend_from_slice(body),
        }
        out.truncate(2 + raw[1] as usize);
        out
    }

    /// An advertising event on one channel: the head buffer's PDU on a primary channel, the
    /// next one (AUX_ADV_IND) on a secondary channel. Returns when the item ends.
    fn advertise(&mut self, bus: &mut dyn BbBus, it: &[u8], ls: u32, l: &[u8], head: u32, channel: u8, now: u64) -> u64 {
        let w = |o: usize| u32::from_le_bytes(it[o..o + 4].try_into().unwrap());
        let hdr = if channel >= 37 { Some(head) } else { self.next_hdr(bus, head) };
        let Some(raw) = hdr.and_then(|h| self.tx_pdu(bus, h)) else { return now + 100 };
        let (adv_a, random) = self.own_address(l);
        let mut pdu = self.air_pdu(&raw, &adv_a, random, None);
        // ADV_EXT_IND: the AuxPtr's offset for this channel, in 30 µs units, from item +20
        // bits 23:16 (**guess**: the values match the secondary item's start)
        if pdu[0] & 15 == 7 && channel >= 37 && pdu.len() > 3 {
            if let Some(at) = aux_ptr_at(&pdu) {
                let off = (w(20) >> 16) & 0xff;
                pdu[at + 1] = off as u8;
                pdu[at + 2] = (pdu[at + 2] & !0x1f) | ((off >> 8) as u8 & 0x1f);
            }
        }
        if self.log { eprintln!("[ble-air] t={now} channel={channel} pdu={}", hex(&pdu)); }
        let (tx_phy, rx_rate) = (rate_phy(w(16) >> 28), (w(16) >> 30) & 3);
        let air = bus.bb_air();
        air.ble_device_tx(channel, &pdu, now);
        let end = now + world::ble::airtime_phy_us(pdu.len(), tx_phy);
        // a PDU that can be answered (connectable or scannable: ADV_IND, ADV_SCAN_IND, an
        // AUX_ADV_IND whose AdvMode is not 0) is followed by a receive window T_IFS later
        let answerable = match pdu[0] & 15 { 0 | 6 => true, 7 => channel < 37 && pdu.len() > 2 && pdu[2] >> 6 != 0, _ => false };
        let listen = if answerable { end + world::ble::T_IFS_US + 80 } else { end };
        air.ble_radio(now, listen, false);
        if answerable {
            // a CONNECT_IND (AUX_CONNECT_REQ on a secondary channel) for this AdvA: the hardware
            // takes it into a receive buffer and, on a secondary channel, answers with the
            // AUX_CONNECT_RSP in the buffer after the AUX_ADV_IND's, InitA as TargetA; it marks
            // the link state connected (+24 bit 20, which `r_ble_lll_adv_recycle_sch_item` reads
            // to end the advertising) and ends the item
            let req = bus.bb_air().ble_adv_response(channel, &pdu, end)
                .filter(|h| h.pdu.len() == 36 && h.pdu[0] & 15 == world::ble::CONNECT_IND && h.pdu[8..14] == adv_a);
            if let Some(h) = req {
                let sm = u16::from_le_bytes([it[32], it[33]]);
                self.receive(bus, ls, &h, channel, sm, rx_rate);
                let req_end = h.start_us + world::ble::airtime_phy_us(h.pdu.len(), rate_phy(rx_rate));
                let mut done = req_end;
                if channel < 37 {
                    let init_a: [u8; 6] = h.pdu[2..8].try_into().unwrap();
                    if let Some(rsp) = hdr.and_then(|h| self.next_hdr(bus, h)).and_then(|n| self.tx_pdu(bus, n)) {
                        let mut rsp = self.air_pdu(&rsp, &adv_a, random, Some(&init_a));
                        rsp[0] = rsp[0] & !0x80 | (h.pdu[0] & 0x40) << 1;
                        let at = req_end + world::ble::T_IFS_US;
                        if self.log { eprintln!("[ble-air] t={at} channel={channel} pdu={}", hex(&rsp)); }
                        bus.bb_air().ble_device_tx(channel, &rsp, at);
                        done = at + world::ble::airtime_phy_us(rsp.len(), tx_phy);
                    }
                }
                let f = Self::rd32(bus, ls + 24);
                Self::wr32(bus, ls + 24, f | 1 << 20);
                return done;
            }
        }
        // the item's end (+12) bounds it
        let limit = w(12) as u64 | (now & !0xffff_ffff);
        listen.min(limit.max(end))
    }

    /// A scan window: what the world sends on `channel` from `from` until `to` goes into the
    /// receive buffers after the link state's receive cursor (+8).
    fn scan(&mut self, bus: &mut dyn BbBus, it: &[u8], ls: u32, _l: &[u8], channel: u8, from: u64, to: u64) {
        let sm = u16::from_le_bytes([it[32], it[33]]);
        let air = bus.bb_air();
        air.ble_radio(from, to, true);
        let heard = air.ble_heard(channel, from, to);
        for h in heard {
            if !bus.bb_air().ble_granted(h.start_us, h.start_us + world::ble::airtime_us(h.pdu.len())) { continue }
            if !self.receive(bus, ls, &h, channel, sm, (u32::from_le_bytes(it[16..20].try_into().unwrap()) >> 30) & 3) { break }
        }
    }

    /// Put a received PDU into a receive buffer and move the receive cursor (link state +8, the
    /// `+4` of a buffer header). Link state +20 bit 27 says whether the cursor's header is still
    /// to be filled (set) or is the last one filled (clear): the PDU goes into the cursor's
    /// buffer or the next one, and the cursor then moves onto the header after the filled one,
    /// or stays on it, with bit 27 clear, when there is none (`ble_single_rx_hdr_move_forward`
    /// moves it so; `r_ble_lll_get_rxed_buffer` takes the buffers before the cursor, and the
    /// cursor's own when bit 27 is clear). The buffer: +12 status (0: received intact) with the
    /// RSSI in +15, +16 the time its first bit began (µs), +20 no resolving list entry
    /// (0xFFFFF), +24 the item's state machine (item +32; `r_ble_lll_scan_rx_process` checks the
    /// scanner's range), +26 the RF channel and +27 the rate, +28 the PDU
    /// (`r_ble_lll_adv_rx_process`, `r_ble_lll_scan_rx_process`).
    fn receive(&mut self, bus: &mut dyn BbBus, ls: u32, h: &world::ble::Heard, channel: u8, sm: u16, rate: u32) -> bool {
        let cursor = Self::rd32(bus, ls + 8);
        let flags = Self::rd32(bus, ls + 20);
        let Some(cur) = self.addr(cursor).map(|a| a - 4) else { return false };
        let target = if flags & 1 << 27 != 0 { Some(cur) } else { self.next_hdr(bus, cur) };
        let Some(target) = target else { self.rx_dropped += 1; return false };
        let Some(buf) = self.addr(Self::rd32(bus, target + 8)) else { self.rx_dropped += 1; return false };
        let mut b = vec![0u8; 28];
        b[12..16].copy_from_slice(&((h.rssi_dbm as u8 as u32) << 24).to_le_bytes());
        b[16..20].copy_from_slice(&(h.start_us as u32).to_le_bytes());
        b[20..24].copy_from_slice(&0x000f_ffffu32.to_le_bytes());
        b[24..26].copy_from_slice(&sm.to_le_bytes());
        b[26] = chan_to_freq(channel) as u8;
        b[27] = rate as u8;
        bus.bb_write(buf + 12, &b[12..28]);
        bus.bb_write(buf + 28, &h.pdu);
        let (to, filled) = match self.next_hdr(bus, target) { Some(n) => (n, true), None => (target, false) };
        Self::wr32(bus, ls + 8, (cursor & !0xf_ffff) | ((to + 4) & 0xf_ffff));
        Self::wr32(bus, ls + 20, if filled { flags | 1 << 27 } else { flags & !(1 << 27) });
        self.received += 1;
        if self.log { eprintln!("[ble-rx] t={} channel={channel} rssi={} pdu={}", h.start_us, h.rssi_dbm, hex(&h.pdu)); }
        true
    }

    /// A connection event as the peripheral: listen through the receive window (item +28 bits
    /// 15:0, µs: 2593 for the first event of a link made with WinSize 2, 2.5 ms and the
    /// widening), answer each PDU of the central T_IFS after it with the next data PDU or an
    /// empty one, and go on while either side has more data (Vol 6 Part B 4.5.6). Link state:
    /// +48 the access address, +36 the CRC initialisation value, +0 the transmit cursor (as the
    /// receive cursor, with +20 bit 26 for "still to send"; `r_ble_lll_get_txed_buffer` takes
    /// back the headers before it), +24 the time of the event's first PDU from the central, which
    /// software takes as proof of life (`r_ble_lll_conn_recycle_sch_item` restarts the
    /// supervision timer when it changes). **Guesses**: where the hardware keeps SN and NESN
    /// (here, per link state and access address in the model), that it sets MD, SN and NESN in
    /// the transmitted buffer's header byte (`ble_single_conn_tx_pdu` does so in the
    /// single-step mode), that an empty PDU leaves only its RSSI in the cursor's buffer
    /// (`r_ble_lll_conn_get_empty_packet_rssi` reads it there), and the central role.
    fn connection(&mut self, bus: &mut dyn BbBus, it: &[u8], ls: u32, l: &[u8], channel: u8, now: u64) -> u64 {
        let w = |o: usize| u32::from_le_bytes(it[o..o + 4].try_into().unwrap());
        let lw = |o: usize| u32::from_le_bytes(l[o..o + 4].try_into().unwrap());
        let aa = lw(48);
        let (tx_phy, rx_rate) = (rate_phy(w(16) >> 28), (w(16) >> 30) & 3);
        let rx_phy = rate_phy(rx_rate);
        let sm = u16::from_le_bytes([it[32], it[33]]);
        let k = match self.seq.iter().position(|e| e.0 == ls) {
            Some(k) if self.seq[k].1 == aa => k,
            Some(k) => { self.seq[k] = (ls, aa, false, false, None); k }
            None => { self.seq.push((ls, aa, false, false, None)); self.seq.len() - 1 }
        };
        let window = (w(28) & 0xffff).max(64) as u64;
        let (mut from, mut to) = (now, now + window);
        let mut end = now + window;
        let mut first = true;
        for _ in 0..32 {
            let Some(h) = bus.bb_air().ble_conn_rx(channel, from, to) else { break };
            if h.pdu.len() < 2 { break }
            let rx_end = h.start_us + world::ble::airtime_phy_us(h.pdu.len(), rx_phy);
            if first {
                let t = h.start_us as u32;
                Self::wr32(bus, ls + 24, t);
                first = false;
            }
            let (rsn, rnesn, rmd) = (h.pdu[0] & 8 != 0, h.pdu[0] & 4 != 0, h.pdu[0] & 0x10 != 0);
            let (_, _, sn, nesn, sent) = self.seq[k];
            // the central acknowledged what was sent last: the transmit cursor moves past it
            if rnesn != sn {
                self.seq[k].2 = !sn;
                if let Some(hdr) = sent { self.tx_acked(bus, ls, hdr); }
                self.seq[k].4 = None;
            }
            if rsn == nesn {
                self.seq[k].3 = !nesn;
                if h.pdu[1] != 0 { self.receive(bus, ls, &h, channel, sm, rx_rate); } else { self.empty_rssi(bus, ls, h.rssi_dbm); }
            }
            // the answer: the PDU at the transmit cursor, or an empty one
            let (_, _, sn, nesn, _) = self.seq[k];
            let (hdr, more) = self.tx_next(bus, ls);
            let mut pdu = match hdr.and_then(|h| self.tx_pdu(bus, h).map(|p| (h, p))) {
                Some((h, p)) => { self.seq[k].4 = Some(h); p }
                None => vec![1, 0],
            };
            pdu[0] = pdu[0] & 3 | (nesn as u8) << 2 | (sn as u8) << 3 | (more as u8) << 4;
            if let Some(h) = self.seq[k].4.filter(|_| hdr.is_some()) {
                if let Some(buf) = self.addr(Self::rd32(bus, h + 8)) { bus.bb_write(buf + 16, &pdu[..1]); }
            }
            let at = rx_end + world::ble::T_IFS_US;
            if self.log { eprintln!("[ble-conn] t={} channel={channel} rx={} tx={}", h.start_us, hex(&h.pdu), hex(&pdu)); }
            bus.bb_air().ble_conn_tx(channel, &pdu, at);
            let tx_end = at + world::ble::airtime_phy_us(pdu.len(), tx_phy);
            bus.bb_air().ble_radio(h.start_us, tx_end, false);
            end = tx_end;
            if !rmd && !more { break }
            from = tx_end + world::ble::T_IFS_US - 2;
            to = tx_end + world::ble::T_IFS_US + 2;
        }
        end
    }

    /// The header the transmit cursor offers: the cursor's own while +20 bit 26 says it is still
    /// to be sent, else the one after it; and whether another follows it (MD).
    fn tx_next(&self, bus: &mut dyn BbBus, ls: u32) -> (Option<u32>, bool) {
        let cursor = Self::rd32(bus, ls);
        let Some(cur) = self.addr(cursor).map(|a| a - 4) else { return (None, false) };
        let to_send = if Self::rd32(bus, ls + 20) & 1 << 26 != 0 { Some(cur) } else { self.next_hdr(bus, cur) };
        // a header whose buffer is itself carries no PDU (software's placeholders)
        let to_send = to_send.filter(|&h| self.addr(Self::rd32(bus, h + 8)).is_some_and(|b| b != h));
        let more = to_send.and_then(|h| self.next_hdr(bus, h)).is_some();
        (to_send, more)
    }
    /// The PDU from header `hdr` was acknowledged: the cursor moves onto the next header (still
    /// to send) or stays on this one (sent).
    fn tx_acked(&mut self, bus: &mut dyn BbBus, ls: u32, hdr: u32) {
        let cursor = Self::rd32(bus, ls);
        let flags = Self::rd32(bus, ls + 20);
        let (to, pending) = match self.next_hdr(bus, hdr) { Some(n) => (n, true), None => (hdr, false) };
        Self::wr32(bus, ls, (cursor & !0xf_ffff) | ((to + 4) & 0xf_ffff));
        Self::wr32(bus, ls + 20, if pending { flags | 1 << 26 } else { flags & !(1 << 26) });
    }
    fn empty_rssi(&mut self, bus: &mut dyn BbBus, ls: u32, rssi: i8) {
        let Some(cur) = self.addr(Self::rd32(bus, ls + 8)).map(|a| a - 4) else { return };
        if let Some(buf) = self.addr(Self::rd32(bus, cur + 8)) {
            Self::wr32(bus, buf + 12, (rssi as u8 as u32) << 24);
        }
    }

    /// The item is over: its status word (+40) loses bit 13, which software set at insertion and
    /// checks to tell executed items from skipped ones (`r_ble_lll_sched_insert_forcibly`,
    /// `r_ble_lll_recycle_sch_in_task`); the scheduler moves on along the item's link, or stops
    /// at the end of the list; ST1 bit 3 tells software (`r_ble_phy_isr` recycles the item).
    fn end_item(&mut self, bus: &mut dyn BbBus, item: u32) {
        self.current = None;
        let st = Self::rd32(bus, item + 40) & !(1 << 13);
        Self::wr32(bus, item + 40, st);
        self.last = Some(item);
        let next = Self::rd32(bus, item) & 0xf_ffff;
        self.ram.write(SCHED_NEXT, next);
        if next == 0 { self.active = false; self.ram.write(SCHED_CUR, item & 0xf_ffff); } else { self.ram.write(SCHED_CUR, ACTIVE | (item & 0xf_ffff)); }
        self.raise(1, ITEM_END);
    }
}

/// The PHY of a rate field (item +16 bits 29:28 transmit, 31:30 receive; `r_ble_phy_rate_to_phy`:
/// 0 LE 1M, 1 LE 2M, 2 and 3 LE Coded, which the world does not carry and is taken as 1M).
pub fn rate_phy(rate: u32) -> u8 { if rate & 3 == 1 { 2 } else { 1 } }

/// The channel index of an RF channel given as MHz above 2402 (`r_ble_phy_freq_to_chan`).
pub fn freq_to_chan(f: u32) -> u8 {
    match f { 0 => 37, 24 => 38, 78 => 39, f if f <= 22 => (f / 2 - 1) as u8, f => (f / 2 - 2) as u8 }
}
/// The RF channel of a channel index, MHz above 2402.
pub fn chan_to_freq(ch: u8) -> u32 {
    match ch { 37 => 0, 38 => 24, 39 => 78, c if c <= 10 => 2 * (c as u32 + 1), c => 2 * (c as u32 + 2) }
}

/// Where the AuxPtr field sits in an extended advertising PDU (Core v5.4 Vol 6 Part B 2.3.4).
fn aux_ptr_at(pdu: &[u8]) -> Option<usize> {
    if pdu.len() < 4 || pdu[2] & 0x3f == 0 { return None }
    let flags = pdu[3];
    if flags & 0x10 == 0 { return None }
    let mut at = 4;
    for (bit, len) in [(1, 6), (2, 6), (4, 1), (8, 2)] { if flags & bit != 0 { at += len } }
    (at + 3 <= pdu.len()).then_some(at)
}

fn hex(b: &[u8]) -> String { b.iter().map(|x| format!("{x:02x}")).collect() }

impl Device for BleBb {
    fn read(&mut self, off: u32) -> u32 {
        match off {
            CLOCK_VALUE => self.now_us() as u32,
            CLOCK_CTRL => self.ram.read(off) & !CLOCK_LATCH,
            SCHED_LOCK => self.ram.read(off) & !LOCK_BUSY,
            INT_ST0 => self.st(0),
            INT_ST1 => self.st(1),
            0x300 => self.raw[0],
            0x310 => self.raw[1],
            // the scheduler's pointers, the interrupt enables and the device address the model uses
            INT_ENA0 | INT_ENA1 | PTR_BASE | SCHED_HEAD | SCHED_CUR | SCHED_NEXT | START | STOP | 0x80c | 0x810 => self.ram.read(off),
            _ => self.ram.fallback_read(off),
        }
    }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect {
        match off {
            INT_CLR0 => self.raw[0] &= !v,
            INT_CLR1 => self.raw[1] &= !v,
            START if v & 1 != 0 => {
                if !self.active {
                    self.active = true;
                    self.last = None;
                    self.current = None;
                    self.head = self.addr(self.ram.read(SCHED_HEAD));
                    let h = self.ram.read(SCHED_HEAD) & 0xf_ffff;
                    self.ram.write(SCHED_CUR, ACTIVE | h);
                    self.ram.write(SCHED_NEXT, h);
                    self.pending = true;
                }
            }
            STOP if v & 1 != 0 => {
                self.active = false;
                self.current = None;
                self.due_us = None;
                let c = self.ram.read(SCHED_CUR) & !(ACTIVE | IN_PROGRESS);
                self.ram.write(SCHED_CUR, c);
            }
            INT_ENA0 | INT_ENA1 | PTR_BASE | SCHED_HEAD | SCHED_CUR | SCHED_NEXT | SCHED_LOCK | CLOCK_CTRL | START | STOP | 0x80c | 0x810 => self.ram.write(off, v),
            _ => self.ram.fallback_write(off, v),
        }
        WriteEffect::NONE
    }
    fn irq_sources(&self) -> u64 { (self.st(0) | self.st(1) != 0) as u64 }
    fn clock(&self) -> Option<ClockDomain> { self.enabled.then_some(ClockDomain::Systimer) }
    fn tick(&mut self, ticks: u64) {
        self.ticks += ticks;
        if self.due_us.is_some_and(|d| d <= self.now_us()) { self.pending = true; }
    }
    fn has_deadline(&self) -> bool { self.enabled }
    fn next_deadline(&self) -> Option<u64> {
        let d = self.due_us?;
        Some((d * self.ticks_per_us).saturating_sub(self.ticks).max(1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use world::ble::{BleAir, Heard};

    const BASE: u32 = 0x4080_0000;
    #[derive(Default)]
    struct Air { sent: Vec<(u8, Vec<u8>, u64)>, heard: Vec<Heard>, central: Vec<Heard> }
    impl BleAir for Air {
        fn ble_heard(&mut self, ch: u8, from: u64, to: u64) -> Vec<Heard> { self.heard.iter().filter(|h| h.channel == ch && (from..to).contains(&h.start_us)).cloned().collect() }
        fn ble_scan_request(&mut self, _: usize, _: u8, _: u64) -> Option<Heard> { None }
        fn ble_device_tx(&mut self, ch: u8, pdu: &[u8], at: u64) { self.sent.push((ch, pdu.to_vec(), at)); }
        fn ble_conn_rx(&mut self, ch: u8, from: u64, to: u64) -> Option<Heard> {
            let i = self.central.iter().position(|h| h.channel == ch && (from..=to).contains(&h.start_us))?;
            Some(self.central.remove(i))
        }
        fn ble_conn_tx(&mut self, ch: u8, pdu: &[u8], at: u64) { self.sent.push((ch, pdu.to_vec(), at)); }
    }
    struct Bus { ram: Vec<u8>, air: Air }
    impl BbBus for Bus {
        fn bb_read(&mut self, a: u32, b: &mut [u8]) -> bool { let o = (a - BASE) as usize; b.copy_from_slice(&self.ram[o..o + b.len()]); true }
        fn bb_write(&mut self, a: u32, d: &[u8]) -> bool { let o = (a - BASE) as usize; self.ram[o..o + d.len()].copy_from_slice(d); true }
        fn bb_air(&mut self) -> &mut dyn BleAir { &mut self.air }
    }
    impl Bus {
        fn new() -> Self { Bus { ram: vec![0; 0x4000], air: Air::default() } }
        fn w(&mut self, a: u32, v: u32) { self.bb_write(BASE + a, &v.to_le_bytes()); }
        fn r(&mut self, a: u32) -> u32 { let mut b = [0; 4]; self.bb_read(BASE + a, &mut b); u32::from_le_bytes(b) }
        /// a buffer header at `h` with data buffer `d` (0: none) and the next header `n`
        fn hdr(&mut self, h: u32, d: u32, n: u32) { self.w(h + 4, if n != 0 { n + 4 } else { 0 }); self.w(h + 8, d); }
        /// an item at `it` for link state `ls`, starting at `t` on RF channel `freq`
        fn item(&mut self, it: u32, ls: u32, t: u32, end: u32, freq: u32) { self.w(it + 4, ls); self.w(it + 8, t); self.w(it + 12, end); self.w(it + 20, freq << 8); self.w(it + 40, 1 << 13); }
    }
    fn run(bb: &mut BleBb, bus: &mut Bus, until_us: u64) {
        while bb.now_us() < until_us {
            bb.tick(16);
            if bb.pending { bb.service(bus); }
        }
    }
    fn start(bb: &mut BleBb, item: u32) { bb.write(INT_ENA1, ITEM_END); bb.write(SCHED_HEAD, item); bb.write(START, 1); }

    #[test]
    fn channels_and_frequencies_agree() {
        for ch in 0..40u8 { assert_eq!(freq_to_chan(chan_to_freq(ch)), ch); }
    }

    #[test]
    fn an_advertising_item_runs_at_its_start_and_ends_with_st1_bit_3() {
        let (mut bb, mut bus) = (BleBb::new(16), Bus::new());
        bb.enable_at(0);
        bb.write(0x80c, 0x4433_2211); bb.write(0x810, 0x6655);
        // link state at 0x100: transmit cursor on header 0x200 (ADV_IND: header, length 6 + 3,
        // the AdvData only: the hardware puts AdvA in), the advertising access address
        bus.w(0x100, 0x204); bus.w(0x100 + 48, world::ble::ADV_ACCESS_ADDRESS);
        bus.hdr(0x200, 0x300, 0);
        bus.ram[0x310..0x315].copy_from_slice(&[0x00, 9, 2, 1, 6]);
        bus.item(0x400, 0x100, 1000, 1500, 0);
        start(&mut bb, 0x400);
        run(&mut bb, &mut bus, 999);
        assert!(bus.air.sent.is_empty());
        assert_eq!(bb.read(SCHED_CUR) >> 31, 1);
        run(&mut bb, &mut bus, 2000);
        assert_eq!(bus.air.sent, vec![(37, vec![0x00, 9, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 2, 1, 6], 1000)]);
        assert_eq!(bus.r(0x400 + 40) & 1 << 13, 0, "executed");
        assert_eq!(bb.read(INT_ST1), ITEM_END);
        assert_eq!(bb.irq_sources(), 1);
        assert_eq!(bb.read(SCHED_CUR) >> 31, 0, "the list ended");
        bb.write(INT_CLR1, ITEM_END);
        assert_eq!(bb.irq_sources(), 0);
    }

    #[test]
    fn a_scan_fills_the_buffer_after_the_cursor_and_moves_onto_it() {
        let (mut bb, mut bus) = (BleBb::new(16), Bus::new());
        bb.enable_at(0);
        // receive cursor on an empty head header 0x200; buffers behind 0x210 and 0x220
        bus.w(0x100 + 8, 0x204); bus.w(0x100 + 48, world::ble::ADV_ACCESS_ADDRESS); bus.w(0x100 + 44, 5000);
        bus.hdr(0x200, 0, 0x210); bus.hdr(0x210, 0x400, 0x220); bus.hdr(0x220, 0x500, 0);
        bus.item(0x600, 0x100, 100, 142, 24);
        bus.ram[0x600 + 32] = 5;
        for (i, t) in [1000u64, 2000].into_iter().enumerate() {
            bus.air.heard.push(Heard { pdu: vec![0x42, 6, 1, 2, 3, 4, 5, i as u8], channel: 38, start_us: t, rssi_dbm: -40, peer: 0 });
        }
        start(&mut bb, 0x600);
        run(&mut bb, &mut bus, 6000);
        assert_eq!(&bus.ram[0x41c..0x424], &[0x42, 6, 1, 2, 3, 4, 5, 0]);
        assert_eq!(&bus.ram[0x51c..0x524], &[0x42, 6, 1, 2, 3, 4, 5, 1]);
        assert_eq!(bus.r(0x40c), (-40i8 as u8 as u32) << 24, "intact, RSSI");
        assert_eq!((bus.r(0x418) & 0xffff, bus.ram[0x41a], bus.ram[0x41b]), (5, 24, 0), "state machine, RF channel, rate");
        assert_eq!(bus.r(0x108) & 0xf_ffff, 0x224, "the cursor on the last filled header");
        assert_eq!(bus.r(0x114) & 1 << 27, 0, "which is filled");
    }

    #[test]
    fn a_peripheral_answers_the_central_and_moves_its_cursor_when_acknowledged() {
        let (mut bb, mut bus) = (BleBb::new(16), Bus::new());
        bb.enable_at(0);
        let aa = 0x5065_4c6d;
        // transmit cursor on a placeholder head (its buffer is itself) followed by one PDU
        bus.w(0x100, 0x204); bus.w(0x100 + 8, 0x284); bus.w(0x100 + 48, aa);
        bus.hdr(0x200, 0x200, 0x210); bus.hdr(0x210, 0x400, 0);
        bus.ram[0x410..0x413].copy_from_slice(&[0x03, 1, 0x12]);
        bus.hdr(0x280, 0, 0x290); bus.hdr(0x290, 0x500, 0);
        bus.item(0x600, 0x100, 100, 0, 2 * (5 + 1));
        bus.w(0x600 + 28, 500);
        // the central's empty PDU (SN 0, NESN 0, more data), then after the answer one acknowledging it
        bus.air.central.push(Heard { pdu: vec![0x01 | 0x10, 0], channel: 5, start_us: 300, rssi_dbm: -50, peer: 0 });
        let second = 300 + world::ble::airtime_us(2) + 150 + world::ble::airtime_us(3) + 150;
        bus.air.central.push(Heard { pdu: vec![0x01 | 0x08 | 0x04, 0], channel: 5, start_us: second, rssi_dbm: -50, peer: 0 });
        start(&mut bb, 0x600);
        run(&mut bb, &mut bus, 3000);
        let answers: Vec<_> = bus.air.sent.iter().map(|(_, p, _)| p.clone()).collect();
        // the control PDU with NESN 1 and no more data; then an empty one with SN 1, NESN 0
        assert_eq!(answers, vec![vec![0x03 | 0x04, 1, 0x12], vec![0x01 | 0x08, 0]]);
        assert_eq!(bus.air.sent[0].2, 300 + world::ble::airtime_us(2) + 150);
        assert_eq!(bus.r(0x100) & 0xf_ffff, 0x214, "the cursor on the acknowledged header");
        assert_eq!(bus.r(0x114) & 1 << 26, 0, "which was sent");
        assert_eq!(bus.r(0x100 + 24), 300, "the event's first PDU from the central");
    }
}
