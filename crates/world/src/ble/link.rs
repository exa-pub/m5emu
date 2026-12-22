//! Connections at the link layer (Core v5.4 Vol 6 Part B 4.5): one end of a connection in the
//! world, the central (the phone that connects to the device) or a peripheral (a peer the device
//! connects to). It speaks data channel PDUs as on air, header and payload without preamble,
//! access address and CRC, so a controller model that runs the firmware's own link layer can
//! exchange them with it.
//!
//! Sources: the Core specification v5.4 Vol 6 Part B (2.1.2 access address, 2.3.3.1 CONNECT_IND,
//! 2.4 data channel PDU, 4.5.1 connection events, 4.5.3-4.5.5 setup and supervision, 4.5.8
//! channel selection, 4.5.9 acknowledgement and flow control, 2.4.2 LL control PDUs) as Apache
//! NimBLE's controller implements it, in the copy ESP-IDF v5.5 ships
//! (components/bt/host/nimble/nimble, espressif/esp-nimble at cc3ac5416b46): `ble_ll_conn.c`
//! (`ble_ll_conn_calc_dci_csa1`, `ble_ll_conn_created`), `ble_ll_utils.c` (CSA #2, the access
//! address rules), `ble_ll_ctrl.h` (control opcodes and lengths), `ble_ll.h` (header bits,
//! feature bits); the sample data of Core Vol 6 Part C 3 as NimBLE's `ble_ll_csa2_test.c`
//! checks it.
//!
//! Each end's clock runs `drift_ppm` off the device's: the central sends the first PDU of each
//! event at its anchor as its own clock counts the intervals, the device answers T_IFS after the
//! end of the PDU it received, and the exchange goes on while either side has more data (MD) or
//! a PDU awaits its acknowledgement. A peripheral resynchronises its anchor on the central's
//! first PDU of every event and widens its window by both ends' sleep clock accuracy times the
//! time since that anchor (4.5.7). Every PDU's loss is decided by the caller
//! (`world::ble::Ble`, from the medium).
use crate::capture::{self, BlePdu, Direction};
use std::collections::VecDeque;

/// The interframe space, µs.
pub const T_IFS_US: u64 = 150;
/// 1.25 ms: the unit of connection intervals, window offsets and sizes, and transmitWindowDelay
/// for a CONNECT_IND on the 1M PHY (Vol 6 Part B 4.5.3; `ble_ll_conn_created`: `+ 1250`).
pub const UNIT_US: u64 = 1250;
/// The receiver of a peripheral accepts a central's PDU this far beyond its window widening
/// (rounding, and the interframe space's tolerance).
const WIDENING_US: u64 = 32;
/// A world peripheral's own sleep clock accuracy, ppm (the bound of SCA 5, 31-50 ppm).
const OWN_SCA_PPM: u64 = 50;
/// The bound of each Sleep Clock Accuracy value of a CONNECT_IND, ppm (Vol 6 Part B 2.3.3.1,
/// table 2.17).
const SCA_PPM: [u64; 8] = [500, 250, 150, 100, 75, 50, 30, 20];

/// The reason a link ends when a procedure's instant has already passed (Instant Passed, Core
/// v5.4 Vol 1 Part F; `ble.h` `BLE_ERR_INSTANT_PASSED`).
pub const INSTANT_PASSED: u8 = 0x28;

/// Data channel PDU header bits (Vol 6 Part B 2.4; `ble_ll.h` `BLE_LL_DATA_HDR_*`).
pub const LLID_CONTINUATION: u8 = 1;
pub const LLID_START: u8 = 2;
pub const LLID_CONTROL: u8 = 3;
const NESN: u8 = 0x04;
const SN: u8 = 0x08;
const MD: u8 = 0x10;

/// LL control opcodes (Vol 6 Part B 2.4.2; `ble_ll_ctrl.h`).
pub mod op {
    pub const CONNECTION_UPDATE_IND: u8 = 0x00;
    pub const CHANNEL_MAP_IND: u8 = 0x01;
    pub const TERMINATE_IND: u8 = 0x02;
    pub const UNKNOWN_RSP: u8 = 0x07;
    pub const FEATURE_REQ: u8 = 0x08;
    pub const FEATURE_RSP: u8 = 0x09;
    pub const VERSION_IND: u8 = 0x0c;
    pub const REJECT_IND: u8 = 0x0d;
    pub const PERIPHERAL_FEATURE_REQ: u8 = 0x0e;
    pub const REJECT_EXT_IND: u8 = 0x11;
    pub const PING_REQ: u8 = 0x12;
    pub const PING_RSP: u8 = 0x13;
    pub const LENGTH_REQ: u8 = 0x14;
    pub const LENGTH_RSP: u8 = 0x15;
}

/// The world's link layers support LE Data Packet Length Extension (bit 5) and Channel Selection
/// Algorithm #2 (bit 14) (`ble_ll.h` `BLE_LL_FEAT_DATA_LEN_EXT`, `BLE_LL_FEAT_CSA2`).
pub const FEATURES: u64 = 0x20 | 0x4000;
/// LL_VERSION_IND: Core v5.4 (13), company 0xFFFF (not assigned: for tests), subversion 0.
const VERSION: [u8; 5] = [13, 0xff, 0xff, 0, 0];

/// The parameters a CONNECT_IND carries (Vol 6 Part B 2.3.3.1, LLData).
#[derive(Clone, Debug, PartialEq, emu_snap::Snap)]
pub struct ConnParams {
    pub access_address: u32,
    pub crc_init: u32,
    /// transmitWindowSize and transmitWindowOffset, in 1.25 ms
    pub win_size: u8,
    pub win_offset: u16,
    /// connInterval in 1.25 ms, connPeripheralLatency in events, connSupervisionTimeout in 10 ms
    pub interval: u16,
    pub latency: u16,
    pub timeout: u16,
    /// the data channels in use, bit n of byte n/8 for channel n
    pub channel_map: [u8; 5],
    pub hop: u8,
    pub sca: u8,
    /// Channel Selection Algorithm #2 (both sides set ChSel)
    pub csa2: bool,
    /// the PHY the link runs on: 1 (LE 1M) or 2 (LE 2M), the PHY of the CONNECT_IND or
    /// AUX_CONNECT_REQ (Vol 6 Part B 4.5.1)
    pub phy: u8,
    /// made by an AUX_CONNECT_REQ on a secondary advertising channel: transmitWindowDelay is
    /// 2.5 ms on LE 1M and 2M rather than 1.25 ms (Vol 6 Part B 4.5.3)
    pub aux: bool,
}

impl ConnParams {
    /// The CONNECT_IND PDU (header and payload) from `init_a` to `adv_a`.
    pub fn connect_ind(&self, init_a: &[u8; 6], init_random: bool, adv_a: &[u8; 6], adv_random: bool) -> Vec<u8> {
        let mut p = vec![super::CONNECT_IND | (self.csa2 as u8) << 5 | (init_random as u8) << 6 | (adv_random as u8) << 7, 34];
        p.extend_from_slice(init_a);
        p.extend_from_slice(adv_a);
        p.extend_from_slice(&self.access_address.to_le_bytes());
        p.extend_from_slice(&self.crc_init.to_le_bytes()[..3]);
        p.push(self.win_size);
        p.extend_from_slice(&self.win_offset.to_le_bytes());
        p.extend_from_slice(&self.interval.to_le_bytes());
        p.extend_from_slice(&self.latency.to_le_bytes());
        p.extend_from_slice(&self.timeout.to_le_bytes());
        p.extend_from_slice(&self.channel_map);
        p.push(self.hop & 0x1f | self.sca << 5);
        p
    }
    /// The initiator's and advertiser's addresses and the parameters of a CONNECT_IND.
    pub fn parse(pdu: &[u8]) -> Option<([u8; 6], [u8; 6], ConnParams)> {
        if pdu.len() != 36 || pdu[0] & 15 != super::CONNECT_IND || pdu[1] != 34 { return None }
        let w = |i: usize| u16::from_le_bytes([pdu[i], pdu[i + 1]]);
        let mut channel_map: [u8; 5] = pdu[30..35].try_into().unwrap();
        channel_map[4] &= 0x1f;
        Some((pdu[2..8].try_into().unwrap(), pdu[8..14].try_into().unwrap(), ConnParams {
            access_address: u32::from_le_bytes(pdu[14..18].try_into().unwrap()),
            crc_init: u32::from_le_bytes([pdu[18], pdu[19], pdu[20], 0]),
            win_size: pdu[21], win_offset: w(22), interval: w(24), latency: w(26), timeout: w(28),
            channel_map, hop: pdu[35] & 0x1f, sca: pdu[35] >> 5, csa2: pdu[0] & 0x20 != 0, phy: 1, aux: false,
        }))
    }
    fn used(&self) -> Vec<u8> { used_channels(&self.channel_map) }
    /// How many data channels the map uses: a peripheral refuses a CONNECT_IND with fewer than
    /// two (`ble_ll_conn_periph_start`: `chan_map_used < 2` → `err_periph_start`).
    pub fn used_channels(&self) -> usize { self.used().len() }
}

/// The data channels a map uses (bit n of byte n/8 for channel n, 0..36).
fn used_channels(map: &[u8; 5]) -> Vec<u8> { (0..37u8).filter(|&c| map[c as usize / 8] & 1 << (c % 8) != 0).collect() }

/// Whether `aa` may be a connection's access address (Vol 6 Part B 2.1.2, as
/// `ble_ll_utils_verify_aa` checks it, including its rules for the coded PHY).
pub fn valid_access_address(aa: u32) -> bool {
    let (low, high) = (aa & 0xffff, aa >> 16);
    if low == high { return false }
    let top = ((high as u16 as i16) >> 10) as i32;
    if (top ^ (top >> 1)).count_ones() < 2 { return false }
    if (aa ^ super::ADV_ACCESS_ADDRESS).count_ones() <= 1 { return false }
    let (mut transitions, mut consecutive, mut ones) = (0u32, 1u32, 0u32);
    for bit in 1..32 {
        let (prev, cur) = (aa >> (bit - 1) & 1, aa >> bit & 1);
        if cur != prev { transitions += 1; consecutive = 1 } else { consecutive += 1 }
        ones += prev;
        if bit == 8 && ones < 3 { return false }
        if bit == 16 && transitions > 11 { return false }
        if consecutive > 6 { return false }
    }
    transitions <= 24
}

/// The data channel of each connection event (Vol 6 Part B 4.5.8).
#[derive(Clone, Debug, emu_snap::Snap)]
struct Channels { used: Vec<u8>, map: [u8; 5], hop: u8, csa2: bool, channel_id: u16, last_unmapped: u8 }

impl Channels {
    fn new(p: &ConnParams) -> Self {
        Channels { used: p.used(), map: p.channel_map, hop: p.hop, csa2: p.csa2,
                   channel_id: ((p.access_address >> 16) ^ (p.access_address & 0xffff)) as u16, last_unmapped: 0 }
    }
    fn is_used(&self, c: u8) -> bool { self.map[c as usize / 8] & 1 << (c % 8) != 0 }
    /// A new channel map from the event of its instant on (Vol 6 Part B 5.1.2); Algorithm #1
    /// goes on from the last unmapped channel.
    fn set_map(&mut self, map: [u8; 5]) {
        self.map = map;
        self.map[4] &= 0x1f;
        self.used = used_channels(&self.map);
    }
    /// The channel of event `counter`. Algorithm #1 depends on the last event's unmapped channel,
    /// so it must be asked once per event, in order.
    fn next(&mut self, counter: u16) -> u8 {
        // a link never runs on fewer than two used channels (`ble_ll_conn_periph_start` and the
        // channel map update refuse them); an empty map must still not divide by zero
        if self.used.is_empty() { return counter as u8 % 37 }
        if self.csa2 { return csa2(counter, self.channel_id, &self.used, &self.map) }
        // Vol 6 Part B 4.5.8.2: (lastUnmappedChannel + hopIncrement) mod 37, remapped by
        // unmappedChannel mod numUsedChannels when unused (`ble_ll_conn_calc_dci_csa1`)
        let unmapped = (self.last_unmapped + self.hop) % 37;
        self.last_unmapped = unmapped;
        if self.is_used(unmapped) { unmapped } else { self.used[unmapped as usize % self.used.len()] }
    }
}

/// The data channel of an event under Algorithm #1 from its unmapped channel and the channel
/// map (bit n of byte n/8 for channel n): used as is, else the used channel at unmapped mod the
/// number of used channels (Vol 6 Part B 4.5.8.2).
pub fn csa1_remap(unmapped: u8, map: &[u8; 5]) -> u8 {
    let used: Vec<u8> = (0..37u8).filter(|&c| map[c as usize / 8] & 1 << (c % 8) != 0).collect();
    if used.is_empty() || used.contains(&unmapped) { unmapped } else { used[unmapped as usize % used.len()] }
}
/// The data channel of event `counter` under Algorithm #2 for a link's access address.
pub fn csa2_channel(counter: u16, access_address: u32, map: &[u8; 5]) -> u8 {
    let used: Vec<u8> = (0..37u8).filter(|&c| map[c as usize / 8] & 1 << (c % 8) != 0).collect();
    if used.is_empty() { return 0 }
    csa2(counter, ((access_address >> 16) ^ (access_address & 0xffff)) as u16, &used, map)
}

/// Channel Selection Algorithm #2 (Vol 6 Part B 4.5.8.3; `ble_ll_utils_dci_csa2`).
fn csa2(counter: u16, channel_id: u16, used: &[u8], map: &[u8; 5]) -> u8 {
    let perm = |v: u32| -> u32 { ((v as u8).reverse_bits() as u32) | ((((v >> 8) as u8).reverse_bits() as u32) << 8) };
    let mam = |a: u32| (17 * a + channel_id as u32) % 65536;
    let mut prn = (counter ^ channel_id) as u32;
    for _ in 0..3 { prn = mam(perm(prn)); }
    let prn_e = prn ^ channel_id as u32;
    let unmapped = (prn_e % 37) as u8;
    if map[unmapped as usize / 8] & 1 << (unmapped % 8) != 0 { unmapped } else { used[(used.len() as u32 * prn_e / 65536) as usize] }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, emu_snap::Snap)]
pub enum Role { Central, Peripheral }

/// What a link tells the host above it.
#[derive(Clone, Debug, PartialEq, emu_snap::Snap)]
pub enum HostEvent {
    /// the device advertises connectably (its advertising data)
    Advertising(Vec<u8>),
    Connected,
    /// the link ended, with the reason (0x08 connection timeout, 0x13 remote user terminated,
    /// 0x3e connection failed to be established)
    Disconnected(u8),
    /// an L2CAP frame (channel, payload) for the host
    L2cap(u16, Vec<u8>),
}

/// Where a link stands within its connection events.
#[derive(Clone, Copy, Debug, PartialEq, emu_snap::Snap)]
enum Step {
    /// between events: the next one's first PDU is the central's, at the event's anchor
    Idle,
    /// the central transmits next at `start` (an event's anchor or T_IFS after the peripheral's PDU)
    CentralNext { start: u64 },
    /// the central sent a PDU ending at `end`; the peripheral's answer is due T_IFS later
    AwaitPeripheral { end: u64 },
}

#[derive(Clone, Debug, emu_snap::Snap)]
pub struct Link {
    pub role: Role,
    pub params: ConnParams,
    /// the anchor of the event numbered `base_count` under the current parameters, µs
    base_us: u64,
    base_count: u64,
    /// the current event (connEventCounter, which wraps at 65,536) and its channel; `count`
    /// numbers the events without wrapping, so that anchors far from the base stay right
    pub event: u16,
    count: u64,
    pub channel: u8,
    channels: Channels,
    step: Step,
    /// the transmit sequence number and next expected sequence number
    sn: bool,
    nesn: bool,
    /// the PDU last sent and not yet acknowledged: LLID and payload (sent again with the same SN)
    unacked: Option<(u8, Vec<u8>)>,
    control: VecDeque<Vec<u8>>,
    data: VecDeque<(u8, Vec<u8>)>,
    /// an L2CAP frame being reassembled
    rx: Vec<u8>,
    /// the peripheral answers the PDU it got with this one, at `.0` on `.1` (peripheral role)
    reply: Option<(u64, u8, Vec<u8>)>,
    /// when a valid PDU came last (supervision), and whether one ever came (established)
    last_rx_us: u64,
    pub established: bool,
    /// a connection update taking effect at an instant: (instant, interval, latency, timeout, offset)
    update: Option<(u16, u16, u16, u16, u16)>,
    /// a channel map taking effect at an instant (Vol 6 Part B 5.1.2)
    map_update: Option<(u16, [u8; 5])>,
    /// the remote ended the link (LL_TERMINATE_IND), with this reason, once acknowledged
    terminating: Option<u8>,
    pub closed: Option<u8>,
    /// the host's queue
    pub events: VecDeque<HostEvent>,
    /// the largest payload this end sends (27: no length update of its own)
    max_tx: usize,
    /// the procedures this end started and that await their answer
    awaiting_feature: bool,
    version_sent: bool,
    /// the peer's features and version, once exchanged
    pub peer_features: Option<u64>,
    pub peer_version: Option<[u8; 5]>,
    /// PDUs sent and received (each try), for logs and tests
    pub sent: u64,
    pub received: u64,
    /// how far this end's clock runs off the device's, ppm (positive: its intervals are longer)
    drift_ppm: i32,
    /// the MD bit of the PDU this end sent last
    sent_md: bool,
}

impl Link {
    /// A link from a CONNECT_IND that ended at `end_us`. The central sends its first PDU at the
    /// start of the transmit window, transmitWindowDelay (1.25 ms) + WinOffset after the end of
    /// the CONNECT_IND (Vol 6 Part B 4.5.3); a peripheral listens for it there.
    pub fn new(role: Role, params: ConnParams, end_us: u64) -> Self {
        let mut channels = Channels::new(&params);
        let channel = channels.next(0);
        let delay = if params.aux { 2 * UNIT_US } else { UNIT_US };
        let base_us = end_us + delay + params.win_offset as u64 * UNIT_US;
        let mut l = Link {
            role, params, base_us, base_count: 0, event: 0, count: 0, channel, channels, step: Step::Idle, sn: false, nesn: false,
            unacked: None, control: VecDeque::new(), data: VecDeque::new(), rx: Vec::new(), reply: None,
            last_rx_us: base_us, established: false, update: None, map_update: None, terminating: None, closed: None,
            events: VecDeque::new(), max_tx: 27, awaiting_feature: false, version_sent: false,
            peer_features: None, peer_version: None, sent: 0, received: 0, drift_ppm: 0, sent_md: false,
        };
        if role == Role::Peripheral { l.events.push_back(HostEvent::Connected); }
        if role == Role::Central {
            // the central's host learns of the connection once its CONNECT_IND is sent; it starts
            // the feature exchange as phones do (the version exchange follows its answer)
            l.events.push_back(HostEvent::Connected);
            l.control.push_back(feature_pdu(op::FEATURE_REQ));
            l.awaiting_feature = true;
        }
        l
    }
    /// This end's clock runs `ppm` off the device's.
    pub fn with_drift(mut self, ppm: i32) -> Self { self.drift_ppm = ppm; self }
    /// A PDU of the link for the captured air.
    pub(super) fn capture(&self, dir: Direction, channel: u8, pdu: &[u8], start_us: u64, rssi_dbm: f64) {
        let from_central = (self.role == Role::Central) == (dir == Direction::ToDevice);
        capture::ble(BlePdu { at_us: start_us, dir, channel, phy: self.params.phy, access_address: self.params.access_address, crc_init: self.params.crc_init,
                              from_central: Some(from_central), rssi_dbm: rssi_dbm.round().clamp(-127.0, 20.0) as i8 }, pdu);
    }
    pub fn interval_us(&self) -> u64 { self.params.interval as u64 * UNIT_US }
    /// The airtime of a PDU of `len` bytes on the link's PHY.
    pub fn airtime_us(&self, len: usize) -> u64 { super::airtime_phy_us(len, self.params.phy) }
    /// The anchor of event `k` (connEventCounter, within 32,767 events of the current one), as
    /// this end's clock counts the intervals from the current parameters' base event.
    pub fn anchor_us(&self, k: u16) -> u64 {
        let n = self.count as i64 + k.wrapping_sub(self.event) as i16 as i64 - self.base_count as i64;
        let span = n * self.interval_us() as i64;
        (self.base_us as i64 + span + span * self.drift_ppm as i64 / 1_000_000) as u64
    }
    /// A peripheral's window widening for event `k`: both ends' sleep clock accuracy times the
    /// time since the last anchor it synchronised to (Vol 6 Part B 4.5.7), plus rounding.
    fn widening_us(&self, k: u16) -> u64 {
        let since = self.anchor_us(k).saturating_sub(self.base_us);
        ((SCA_PPM[self.params.sca as usize & 7] + OWN_SCA_PPM) * since).div_ceil(1_000_000) + WIDENING_US
    }
    fn supervision_us(&self) -> u64 {
        // before the first PDU: six connection intervals (Vol 6 Part B 4.5.2)
        if self.established { self.params.timeout as u64 * 10_000 } else { 6 * self.interval_us() }
    }

    /// The host sends an L2CAP frame: fragments of at most 27 bytes, the first with LLID start.
    pub fn send_l2cap(&mut self, cid: u16, payload: &[u8]) {
        let mut frame = (payload.len() as u16).to_le_bytes().to_vec();
        frame.extend_from_slice(&cid.to_le_bytes());
        frame.extend_from_slice(payload);
        for (i, chunk) in frame.chunks(self.max_tx).enumerate() {
            self.data.push_back((if i == 0 { LLID_START } else { LLID_CONTINUATION }, chunk.to_vec()));
        }
    }
    /// The host ends the link (LL_TERMINATE_IND, reason 0x13 remote user terminated).
    pub fn terminate(&mut self) { self.control.push_back(vec![op::TERMINATE_IND, 0x13]); }

    /// The PDU this end sends now: the unacknowledged one again, else the next control or data
    /// PDU, else an empty one.
    fn build(&mut self) -> Vec<u8> {
        if self.unacked.is_none() {
            self.unacked = Some(if let Some(c) = self.control.pop_front() { (LLID_CONTROL, c) }
                                else if let Some(d) = self.data.pop_front() { d }
                                else { (LLID_CONTINUATION, Vec::new()) });
        }
        let (llid, payload) = self.unacked.as_ref().unwrap();
        let more = !self.control.is_empty() || !self.data.is_empty();
        let mut pdu = vec![llid | (self.nesn as u8 * NESN) | (self.sn as u8 * SN) | (more as u8 * MD), payload.len() as u8];
        pdu.extend_from_slice(payload);
        self.sent += 1;
        self.sent_md = more;
        pdu
    }

    /// Close the current event and move to the next: its channel, the instant of an update, the
    /// supervision timeout (`now_us`: the time the event ended).
    fn next_event(&mut self, now_us: u64) {
        self.step = Step::Idle;
        if let Some(reason) = self.terminating.take() { self.close(reason); return }
        let next = self.event.wrapping_add(1);
        if let Some((instant, interval, latency, timeout, offset)) = self.update {
            if instant == next {
                // the new parameters' first anchor: the old anchor of the instant + WinOffset
                self.base_us = self.anchor_us(next) + offset as u64 * UNIT_US;
                self.base_count = self.count + 1;
                self.params.interval = interval;
                self.params.latency = latency;
                self.params.timeout = timeout;
                self.update = None;
            }
        }
        // the new map from the instant's event on; an instant already behind (received in its
        // own event) takes effect at once, as NimBLE does (`ble_ll_conn_next_event`:
        // `(int16_t)(chanmap_instant - event_cntr) <= 0`)
        if let Some((instant, map)) = self.map_update {
            if instant.wrapping_sub(next) as i16 <= 0 {
                self.channels.set_map(map);
                self.params.channel_map = self.channels.map;
                self.map_update = None;
            }
        }
        self.event = next;
        self.count += 1;
        self.channel = self.channels.next(next);
        if now_us.saturating_sub(self.last_rx_us) >= self.supervision_us() {
            self.close(if self.established { 0x08 } else { 0x3e });
        }
    }
    fn close(&mut self, reason: u8) {
        if self.closed.is_none() { self.closed = Some(reason); self.events.push_back(HostEvent::Disconnected(reason)); }
    }

    /// Central: bring the events up to `now_us`: those whose PDU the device let pass end unanswered.
    fn advance(&mut self, now_us: u64) {
        while self.closed.is_none() {
            match self.step {
                Step::Idle => self.step = Step::CentralNext { start: self.anchor_us(self.event) },
                Step::CentralNext { start } if start < now_us => {
                    // sent and not heard (the device listened later): the event ends unanswered
                    self.build();
                    self.next_event(start);
                }
                Step::AwaitPeripheral { end } if end + T_IFS_US + WIDENING_US < now_us => self.next_event(end),
                _ => break,
            }
        }
    }

    /// Central: bring the link up to `now_us` (a device that stopped listening times out).
    pub fn central_advance(&mut self, now_us: u64) { self.advance(now_us) }

    /// Central: what it sends that begins in `[from_us, to_us]`: the start time, channel and PDU.
    /// The caller decides whether the device, listening on its own channel then, hears it.
    pub fn central_tx(&mut self, from_us: u64, to_us: u64) -> Option<(u64, u8, Vec<u8>)> {
        debug_assert_eq!(self.role, Role::Central);
        self.advance(from_us);
        let Step::CentralNext { start } = self.step else { return None };
        if start > to_us || self.closed.is_some() { return None }
        let pdu = self.build();
        self.step = Step::AwaitPeripheral { end: start + self.airtime_us(pdu.len()) };
        Some((start, self.channel, pdu))
    }

    /// Central: the device's PDU that began at `start_us` on `channel` reached it.
    pub fn central_rx(&mut self, channel: u8, pdu: &[u8], start_us: u64) {
        self.advance(start_us);
        let Step::AwaitPeripheral { end } = self.step else { return };
        if channel != self.channel || start_us.abs_diff(end + T_IFS_US) > WIDENING_US { return }
        let md = self.receive(pdu, start_us);
        let end = start_us + self.airtime_us(pdu.len());
        if self.terminating.is_some() {
            // the TERMINATE_IND is acknowledged by the next PDU; the link ends with this event
            self.step = Step::CentralNext { start: end + T_IFS_US };
        } else if md || self.sent_md {
            // the event goes on while either side set MD (4.5.6); what the central queued since
            // waits for the next one
            self.step = Step::CentralNext { start: end + T_IFS_US };
        } else {
            self.next_event(end);
        }
    }

    /// Peripheral: the device (as central) sent `pdu` on `channel` at `start_us`. If the link
    /// listened then (an anchor within its widening, or T_IFS after its own last PDU), it takes
    /// the PDU and answers T_IFS after its end (`peripheral_tx`).
    pub fn peripheral_rx(&mut self, channel: u8, pdu: &[u8], start_us: u64) {
        debug_assert_eq!(self.role, Role::Peripheral);
        self.peripheral_advance(start_us);
        if self.closed.is_some() { return }
        let expected = match self.step {
            Step::CentralNext { start } => start.abs_diff(start_us) <= WIDENING_US,
            Step::Idle => {
                let anchor = self.anchor_us(self.event);
                start_us + self.widening_us(self.event) >= anchor && start_us <= anchor + self.window_us()
            }
            Step::AwaitPeripheral { .. } => false,
        };
        if !expected || channel != self.channel { return }
        if self.step == Step::Idle {
            // the central's first PDU of an event is the anchor the peripheral synchronises to
            // (in the transmit window, the connection's first)
            self.base_us = start_us;
            self.base_count = self.count;
        }
        let md = self.receive(pdu, start_us);
        let end = start_us + self.airtime_us(pdu.len());
        let answer = self.build();
        let answer_end = end + T_IFS_US + self.airtime_us(answer.len());
        let answer_md = answer[0] & MD != 0;
        self.reply = Some((end + T_IFS_US, channel, answer));
        if md || answer_md || self.terminating.is_some() {
            self.step = Step::CentralNext { start: answer_end + T_IFS_US };
        } else {
            self.step = Step::AwaitPeripheral { end: answer_end };
        }
    }
    /// Before the first PDU the peripheral listens through the transmit window; after it, only
    /// around the anchor; either widened.
    fn window_us(&self) -> u64 {
        let widening = self.widening_us(self.event);
        if self.established { widening } else { self.params.win_size as u64 * UNIT_US + widening }
    }

    /// Peripheral: its answer that begins in `[from_us, to_us]` on `channel`, if any.
    pub fn peripheral_tx(&mut self, channel: u8, from_us: u64, to_us: u64) -> Option<(u64, Vec<u8>)> {
        let (start, ch, _) = self.reply.as_ref()?;
        if *start < from_us || *start > to_us || *ch != channel { return None }
        let (start, _, pdu) = self.reply.take()?;
        if let Step::AwaitPeripheral { end } = self.step {
            // nothing more on either side: the event is over
            self.next_event(end);
        }
        Some((start, pdu))
    }
    /// Peripheral: bring the link up to `now_us` (supervision while the device is silent).
    pub fn peripheral_advance(&mut self, now_us: u64) {
        // the central did not go on with the event (`CentralNext`), or the device did not take
        // the last answer (`AwaitPeripheral`): the event is over
        if let Step::AwaitPeripheral { end: t } | Step::CentralNext { start: t } = self.step {
            if t + WIDENING_US < now_us { self.reply = None; self.next_event(t); }
        }
        while self.closed.is_none() && self.step == Step::Idle && now_us > self.anchor_us(self.event) + self.window_us() {
            let anchor = self.anchor_us(self.event);
            self.next_event(anchor);
        }
    }

    /// A PDU from the other end reached this one: acknowledgement, new data. Returns its MD bit.
    fn receive(&mut self, pdu: &[u8], at_us: u64) -> bool {
        self.received += 1;
        self.last_rx_us = at_us;
        self.established = true;
        if pdu.len() < 2 || pdu.len() != 2 + pdu[1] as usize { return false }
        let header = pdu[0];
        if (header & NESN != 0) != self.sn {
            // the other end acknowledged the last PDU
            self.unacked = None;
            self.sn = !self.sn;
        }
        if (header & SN != 0) == self.nesn {
            self.nesn = !self.nesn;
            let payload = &pdu[2..];
            match header & 3 {
                LLID_CONTROL if !payload.is_empty() => self.control_pdu(payload),
                LLID_START => { self.rx.clear(); self.rx.extend_from_slice(payload); self.l2cap_frame() }
                LLID_CONTINUATION if !payload.is_empty() && !self.rx.is_empty() => { self.rx.extend_from_slice(payload); self.l2cap_frame() }
                _ => {}
            }
        }
        header & MD != 0
    }
    fn l2cap_frame(&mut self) {
        if self.rx.len() < 4 { return }
        let len = u16::from_le_bytes([self.rx[0], self.rx[1]]) as usize;
        if self.rx.len() < len + 4 { return }
        let cid = u16::from_le_bytes([self.rx[2], self.rx[3]]);
        let payload = self.rx[4..4 + len].to_vec();
        self.rx.clear();
        if cid == 5 && self.role == Role::Central && payload.first() == Some(&0x12) && payload.len() == 12 {
            // LE signalling: a Connection Parameter Update Request (Core v5.4 Vol 3 Part A 4.20):
            // the central's host accepts it and its link layer updates the connection
            let w = |i: usize| u16::from_le_bytes([payload[i], payload[i + 1]]);
            let (min, max, latency, timeout) = (w(4), w(6), w(8), w(10));
            self.send_l2cap(5, &[0x13, payload[1], 2, 0, 0, 0]);
            self.connection_update(min.max(6).min(max.max(6)), latency, timeout);
            return;
        }
        self.events.push_back(HostEvent::L2cap(cid, payload));
    }
    /// Central: LL_CONNECTION_UPDATE_IND, effective six events after the current one (Vol 6
    /// Part B 5.1.1: the instant should leave the peripheral at least six events).
    pub fn connection_update(&mut self, interval: u16, latency: u16, timeout: u16) {
        let instant = self.event.wrapping_add(6 + self.data.len() as u16 + self.control.len() as u16);
        let mut p = vec![op::CONNECTION_UPDATE_IND, 1];
        for v in [0u16, interval, latency, timeout, instant] { p.extend_from_slice(&v.to_le_bytes()); }
        self.control.push_back(p);
        self.update = Some((instant, interval, latency, timeout, 0));
    }
    /// Central: LL_CHANNEL_MAP_IND, the new map used from its instant on: the current event
    /// plus the peripheral latency plus seven, as NimBLE's central picks it
    /// (`ble_ll_ctrl_chanmap_req_make`: `event_cntr + periph_latency + 6 + 1`). A map of fewer
    /// than two channels is not sent (Vol 6 Part B 5.1.2: at least two used channels).
    pub fn channel_map_update(&mut self, map: [u8; 5]) {
        let mut map = map;
        map[4] &= 0x1f;
        if self.map_update.is_some() || used_channels(&map).len() < 2 { return }
        let instant = self.event.wrapping_add(self.params.latency).wrapping_add(7);
        let mut p = vec![op::CHANNEL_MAP_IND];
        p.extend_from_slice(&map);
        p.extend_from_slice(&instant.to_le_bytes());
        self.control.push_back(p);
        self.map_update = Some((instant, map));
    }
    /// Peripheral: whether a procedure's instant is behind the current event, which ends the
    /// link (Vol 6 Part B 5.1.1, 5.1.2; `ble_ll_ctrl_rx_conn_update`, `_rx_chanmap_req`:
    /// `(instant - event_cntr) & 0xFFFF >= 32767` → `BLE_ERR_INSTANT_PASSED`).
    fn instant_passed(&mut self, instant: u16) -> bool {
        let passed = instant.wrapping_sub(self.event) >= 32767;
        if passed { self.terminating = None; self.close(INSTANT_PASSED); }
        passed
    }
    fn control_pdu(&mut self, p: &[u8]) {
        match p[0] {
            op::TERMINATE_IND if p.len() == 2 => self.terminating = Some(p[1]),
            op::FEATURE_REQ | op::PERIPHERAL_FEATURE_REQ if p.len() == 9 => {
                self.peer_features = Some(u64::from_le_bytes(p[1..9].try_into().unwrap()));
                self.control.push_back(feature_pdu(op::FEATURE_RSP));
            }
            op::FEATURE_RSP if p.len() == 9 => {
                self.peer_features = Some(u64::from_le_bytes(p[1..9].try_into().unwrap()));
                if self.awaiting_feature {
                    self.awaiting_feature = false;
                    if !self.version_sent { self.version_sent = true; self.control.push_back(version_pdu()); }
                }
            }
            op::VERSION_IND if p.len() == 6 => {
                self.peer_version = Some(p[1..6].try_into().unwrap());
                if !self.version_sent { self.version_sent = true; self.control.push_back(version_pdu()); }
            }
            op::PING_REQ => self.control.push_back(vec![op::PING_RSP]),
            op::LENGTH_REQ if p.len() == 9 => {
                // our receiver takes the longest PDUs; our transmitter keeps to 27 bytes
                let mut r = vec![op::LENGTH_RSP];
                for v in [251u16, 2120, 27, 328] { r.extend_from_slice(&v.to_le_bytes()); }
                self.control.push_back(r);
            }
            op::UNKNOWN_RSP | op::REJECT_IND | op::REJECT_EXT_IND | op::LENGTH_RSP | op::PING_RSP => {}
            op::CONNECTION_UPDATE_IND if self.role == Role::Peripheral && p.len() == 12 => {
                let w = |i: usize| u16::from_le_bytes([p[i], p[i + 1]]);
                let (instant, offset) = (w(10), w(2));
                if self.instant_passed(instant) { return }
                // an instant equal to the current event: NimBLE (after the errata) applies the
                // update at the next event without WinOffset (`ble_ll_ctrl_rx_conn_update`)
                let (instant, offset) = if instant == self.event { (instant.wrapping_add(1), 0) } else { (instant, offset) };
                self.update = Some((instant, w(4), w(6), w(8), offset));
            }
            op::CHANNEL_MAP_IND if self.role == Role::Peripheral && p.len() == 8 => {
                let instant = u16::from_le_bytes([p[6], p[7]]);
                let mut map: [u8; 5] = p[1..6].try_into().unwrap();
                map[4] &= 0x1f;
                // **guess**: a map of fewer than two channels, which a central must not send, is
                // ignored (NimBLE takes it and would divide by zero)
                if !self.instant_passed(instant) && used_channels(&map).len() >= 2 { self.map_update = Some((instant, map)); }
            }
            other => self.control.push_back(vec![op::UNKNOWN_RSP, other]),
        }
    }
}

fn feature_pdu(opcode: u8) -> Vec<u8> {
    let mut p = vec![opcode];
    p.extend_from_slice(&FEATURES.to_le_bytes());
    p
}
fn version_pdu() -> Vec<u8> {
    let mut p = vec![op::VERSION_IND];
    p.extend_from_slice(&VERSION);
    p
}

/// A minimal GATT server for a world peripheral (Core v5.4 Vol 3 Part F and G): Generic Access
/// with the device name, and the peer kind's service. Handles: 1 GAP service, 2-3 the Device
/// Name characteristic and its value, then the kind's service from 4.
#[derive(Clone, Debug, emu_snap::Snap)]
pub struct GattServer {
    /// (handle, type UUID (16-bit), value)
    attributes: Vec<(u16, u16, Vec<u8>)>,
}

impl GattServer {
    pub fn new(name: &str, service: Option<(u16, u16, Vec<u8>)>) -> Self {
        let mut a = vec![(1, 0x2800, vec![0x00, 0x18]), (2, 0x2803, vec![0x02, 3, 0, 0x00, 0x2a]), (3, 0x2a00, name.as_bytes().to_vec())];
        if let Some((uuid, characteristic, value)) = service {
            a.push((4, 0x2800, uuid.to_le_bytes().to_vec()));
            let mut decl = vec![0x02, 6, 0];
            decl.extend_from_slice(&characteristic.to_le_bytes());
            a.push((5, 0x2803, decl));
            a.push((6, characteristic, value));
        }
        GattServer { attributes: a }
    }
    /// The answer to an ATT request (Vol 3 Part F 3.4).
    pub fn request(&self, p: &[u8]) -> Option<Vec<u8>> {
        let error = |op: u8, handle: u16, code: u8| { let mut e = vec![0x01, op]; e.extend_from_slice(&handle.to_le_bytes()); e.push(code); Some(e) };
        let w = |i: usize| p.get(i..i + 2).map(|b| u16::from_le_bytes([b[0], b[1]]));
        match *p.first()? {
            0x02 => Some(vec![0x03, 23, 0]),
            0x10 | 0x08 if p.len() == 7 => {
                // Read By Group Type (primary services) / Read By Type (characteristic declarations)
                let (start, end, kind) = (w(1)?, w(3)?, w(5)?);
                let found: Vec<_> = self.attributes.iter().filter(|(h, t, _)| *h >= start && *h <= end && *t == kind).collect();
                let Some(first) = found.first() else { return error(p[0], start, 0x0a) };
                if p[0] == 0x10 {
                    let mut r = vec![0x11, 6];
                    let group_end = self.attributes.iter().filter(|(h, t, _)| *h > first.0 && *t == 0x2800).map(|(h, _, _)| h - 1).next().unwrap_or(0xffff);
                    r.extend_from_slice(&first.0.to_le_bytes());
                    r.extend_from_slice(&group_end.to_le_bytes());
                    r.extend_from_slice(&first.2);
                    Some(r)
                } else {
                    let mut r = vec![0x09, 2 + first.2.len() as u8];
                    r.extend_from_slice(&first.0.to_le_bytes());
                    r.extend_from_slice(&first.2);
                    Some(r)
                }
            }
            0x04 if p.len() == 5 => {
                let (start, end) = (w(1)?, w(3)?);
                let Some((h, t, _)) = self.attributes.iter().find(|(h, _, _)| *h >= start && *h <= end) else { return error(4, start, 0x0a) };
                let mut r = vec![0x05, 1];
                r.extend_from_slice(&h.to_le_bytes());
                r.extend_from_slice(&t.to_le_bytes());
                Some(r)
            }
            0x0a if p.len() == 3 => {
                let handle = w(1)?;
                match self.attributes.iter().find(|(h, _, _)| *h == handle) {
                    Some((_, _, v)) => { let mut r = vec![0x0b]; r.extend_from_slice(&v[..v.len().min(22)]); Some(r) }
                    None => error(0x0a, handle, 0x01),
                }
            }
            0x12 if p.len() >= 3 => error(0x12, w(1)?, 0x03),
            // other requests (even opcodes below 0x40, not a confirmation): Request Not Supported
            op if op & 0x40 == 0 && op & 1 == 0 && op != 0x1e => error(op, 0, 0x06),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn params(csa2: bool) -> ConnParams {
        ConnParams { access_address: 0x7176_4129, crc_init: 0x55_5555, win_size: 2, win_offset: 0, interval: 24, latency: 0, timeout: 100,
                     channel_map: [0xff, 0xff, 0xff, 0xff, 0x1f], hop: 7, sca: 5, csa2, phy: 1, aux: false }
    }

    #[test]
    fn csa2_matches_the_specifications_sample_data() {
        // Core Vol 6 Part C 3.1 and 3.2 as NimBLE's ble_ll_csa2_test checks them
        let id = (0x8e89u32 ^ 0xbed6) as u16;
        let all: Vec<u8> = (0..37).collect();
        let full = [0xff, 0xff, 0xff, 0xff, 0x1f];
        assert_eq!([1, 2, 3].map(|k| csa2(k, id, &all, &full)), [20, 6, 21]);
        let map = [0x00, 0x06, 0xe0, 0x00, 0x1e];
        let used: Vec<u8> = (0..37u8).filter(|&c| map[c as usize / 8] & 1 << (c % 8) != 0).collect();
        assert_eq!(used.len(), 9);
        assert_eq!([6, 7, 8].map(|k| csa2(k, id, &used, &map)), [23, 9, 34]);
    }

    #[test]
    fn csa1_hops_and_remaps_unused_channels() {
        let mut p = params(false);
        p.channel_map = [0xfe, 0xff, 0xff, 0xff, 0x1f]; // channel 0 unused
        let mut c = Channels::new(&p);
        let seq: Vec<u8> = (0..6).map(|k| c.next(k)).collect();
        // unmapped 7, 14, 21, 28, 35, 5; none is 0
        assert_eq!(seq, [7, 14, 21, 28, 35, 5]);
        // after 37 events the unmapped channel is back at 0, which is unused: remapping index
        // 0 mod 36 picks the first used channel
        let last = (6..37).map(|k| c.next(k)).last().unwrap();
        assert_eq!(last, 1);
    }

    #[test]
    fn connect_ind_round_trips_and_access_addresses_follow_the_rules() {
        let p = params(true);
        let pdu = p.connect_ind(&[1, 2, 3, 4, 5, 0xc6], true, &[9, 8, 7, 6, 5, 4], false);
        assert_eq!(pdu.len(), 36);
        assert_eq!(pdu[0], 0x65);
        let (init, adv, q) = ConnParams::parse(&pdu).unwrap();
        assert_eq!((init, adv, q), ([1, 2, 3, 4, 5, 0xc6], [9, 8, 7, 6, 5, 4], p));
        assert!(!valid_access_address(super::super::ADV_ACCESS_ADDRESS));
        assert!(!valid_access_address(super::super::ADV_ACCESS_ADDRESS ^ 0x100));
        assert!(!valid_access_address(0x1234_1234));
        assert!(!valid_access_address(0x0000_00ff), "too many zeros in a row");
        assert!(valid_access_address(0x7176_4129));
    }

    /// A world central and a world peripheral on an ideal air: the central's host reads the
    /// peripheral's device name through GATT.
    #[test]
    fn a_central_and_a_peripheral_exchange_att_with_acknowledgements() {
        let p = params(true);
        let mut c = Link::new(Role::Central, p.clone(), 1_000);
        let mut r = Link::new(Role::Peripheral, p, 1_000);
        let server = GattServer::new("thermo", Some((0x180d, 0x2a38, vec![1])));
        assert_eq!(c.events.pop_front(), Some(HostEvent::Connected));
        c.send_l2cap(4, &[0x0a, 3, 0]);
        let mut t = 0u64;
        let mut name = None;
        for _ in 0..2000 {
            // the central's next PDU, wherever it falls
            let Some((start, ch, pdu)) = c.central_tx(t, t + 1_000_000) else { break };
            r.peripheral_rx(ch, &pdu, start);
            let end = start + super::super::airtime_us(pdu.len());
            if let Some((s, answer)) = r.peripheral_tx(ch, end, end + 1_000) {
                c.central_rx(ch, &answer, s);
                t = s + super::super::airtime_us(answer.len());
            } else { t = end + 1; }
            while let Some(e) = r.events.pop_front() {
                if let HostEvent::L2cap(4, req) = e { if let Some(a) = server.request(&req) { r.send_l2cap(4, &a); } }
            }
            while let Some(e) = c.events.pop_front() {
                if let HostEvent::L2cap(4, a) = e { name = Some(a); }
            }
            if name.is_some() && c.peer_version.is_some() { break }
        }
        assert_eq!(name.as_deref(), Some(&b"\x0bthermo"[..]));
        assert_eq!(c.peer_features, Some(FEATURES));
        assert_eq!(c.peer_version, Some(VERSION), "the version exchange follows the feature exchange");
        assert!(c.closed.is_none() && r.closed.is_none());
        assert_eq!(c.channel, r.channel, "both ends hop alike");
    }

    /// Clocks 20 ppm apart either way: the central's anchors drift from nominal, and the
    /// peripheral follows them by resynchronising each event within its widened window.
    #[test]
    fn a_peripheral_follows_a_drifting_central() {
        let p = params(false);
        let mut c = Link::new(Role::Central, p.clone(), 0).with_drift(20);
        let mut r = Link::new(Role::Peripheral, p, 0).with_drift(-20);
        let mut t = 0u64;
        let mut events = 0;
        while events < 400 {
            let Some((start, ch, pdu)) = c.central_tx(t, t + 1_000_000) else { break };
            r.peripheral_rx(ch, &pdu, start);
            let end = start + super::super::airtime_us(pdu.len());
            let (s, answer) = r.peripheral_tx(ch, end, end + 1_000).expect("the peripheral heard its central");
            c.central_rx(ch, &answer, s);
            t = s + super::super::airtime_us(answer.len());
            events += 1;
        }
        assert_eq!(events, 400);
        // 400 intervals of 30 ms at +20 ppm: 240 µs later than nominal
        assert_eq!(c.anchor_us(400) - (UNIT_US + 400 * 30_000), 240);
        assert!(c.closed.is_none() && r.closed.is_none());
        assert_eq!(r.widening_us(r.event), (50 + 50) * 30_000 / 1_000_000 + WIDENING_US, "one interval since the last anchor");
    }

    /// Run a world central and a world peripheral on an ideal air for `events` events, calling
    /// `each` with both after every event.
    fn run(c: &mut Link, r: &mut Link, events: u32, mut each: impl FnMut(&mut Link, &mut Link)) -> u32 {
        let mut t = 0u64;
        let mut n = 0;
        while n < events {
            let Some((start, ch, pdu)) = c.central_tx(t, t + 1_000_000) else { break };
            r.peripheral_rx(ch, &pdu, start);
            let end = start + super::super::airtime_us(pdu.len());
            let Some((s, answer)) = r.peripheral_tx(ch, end, end + 1_000) else { break };
            c.central_rx(ch, &answer, s);
            t = s + super::super::airtime_us(answer.len());
            n += 1;
            each(c, r);
        }
        n
    }

    /// connEventCounter wraps at 65,536; the central's anchors must not (7.5 ms intervals: past
    /// 65,536 events is 8 minutes 12 s).
    #[test]
    fn a_link_outlives_the_event_counter_wrap() {
        let mut p = params(false);
        p.interval = 6;
        let mut c = Link::new(Role::Central, p.clone(), 0).with_drift(15);
        let mut r = Link::new(Role::Peripheral, p, 0).with_drift(-15);
        assert_eq!(run(&mut c, &mut r, 70_000, |_, _| {}), 70_000);
        assert!(c.closed.is_none() && r.closed.is_none(), "{:?} {:?}", c.closed, r.closed);
        assert_eq!((c.event, r.event), ((70_000u32 % 65_536) as u16, (70_000u32 % 65_536) as u16));
        // 70,000 intervals of 7.5 ms at +15 ppm: 7,875 µs later than nominal
        assert_eq!(c.anchor_us(c.event) - (UNIT_US + 70_000 * 7_500), 7_875);
    }

    /// LL_CHANNEL_MAP_IND (Vol 6 Part B 5.1.2): both ends move to the new map at its instant
    /// and keep hopping alike; a map whose instant has passed ends the link.
    #[test]
    fn a_channel_map_update_takes_effect_at_its_instant() {
        for csa2 in [false, true] {
            let p = params(csa2);
            let mut c = Link::new(Role::Central, p.clone(), 0);
            let mut r = Link::new(Role::Peripheral, p, 0);
            assert_eq!(run(&mut c, &mut r, 20, |_, _| {}), 20);
            let map = [0x0f, 0x00, 0x00, 0x00, 0x10]; // channels 0-3 and 36
            c.channel_map_update(map);
            let instant = c.event.wrapping_add(7);
            let mut seen = Vec::new();
            run(&mut c, &mut r, 60, |c, r| {
                assert_eq!(c.channel, r.channel, "both ends hop alike at event {}", c.event);
                if c.event.wrapping_sub(instant) < 1000 { seen.push(c.channel); }
            });
            assert!(c.closed.is_none() && r.closed.is_none());
            assert_eq!(r.params.channel_map, map);
            assert!(seen.len() > 40 && seen.iter().all(|ch| [0, 1, 2, 3, 36].contains(ch)), "{seen:?}");
        }
        // the instant is behind the peripheral's event counter
        let mut r = Link::new(Role::Peripheral, params(false), 0);
        r.event = 100;
        let mut pdu = vec![op::CHANNEL_MAP_IND, 0xff, 0, 0, 0, 0];
        pdu.extend_from_slice(&99u16.to_le_bytes());
        r.control_pdu(&pdu);
        assert_eq!(r.closed, Some(INSTANT_PASSED));
    }

    #[test]
    fn an_empty_channel_map_hops_without_dividing_by_zero() {
        let mut p = params(false);
        p.channel_map = [0; 5];
        assert_eq!(p.used_channels(), 0);
        let mut c = Channels::new(&p);
        for k in 0..40 { assert!(c.next(k) < 37); }
        p.csa2 = true;
        let mut c = Channels::new(&p);
        for k in 0..40 { assert!(c.next(k) < 37); }
        assert_eq!(csa1_remap(5, &[0; 5]), 5);
    }

    #[test]
    fn a_silent_peripheral_times_out_and_a_lost_answer_is_sent_again() {
        let p = params(false);
        let mut c = Link::new(Role::Central, p.clone(), 0);
        c.events.clear();
        // never established: six intervals
        assert!(c.central_tx(0, 1_000_000).is_some());
        c.advance(10 * 30_000);
        assert_eq!(c.events.pop_front(), Some(HostEvent::Disconnected(0x3e)));

        let mut c = Link::new(Role::Central, p.clone(), 0);
        let mut r = Link::new(Role::Peripheral, p, 0);
        c.send_l2cap(4, &[0x0a, 3, 0]);
        // event 0: the central's FEATURE_REQ; the peripheral's answer is lost
        let (s, ch, pdu) = c.central_tx(0, 10_000).unwrap();
        r.peripheral_rx(ch, &pdu, s);
        let (_, lost) = r.peripheral_tx(ch, 0, u64::MAX).unwrap();
        assert_eq!(lost[0] & 3, LLID_CONTROL, "the peripheral answers the feature request");
        // event 1: the central sends the same PDU again (no acknowledgement came)
        let (s1, ch1, again) = c.central_tx(s + 2_000, s + 100_000).unwrap();
        assert_eq!(again[0] & !NESN & !MD, pdu[0] & !NESN & !MD);
        assert_eq!(&again[2..], &pdu[2..]);
        r.peripheral_rx(ch1, &again, s1);
        let (s2, answer) = r.peripheral_tx(ch1, 0, u64::MAX).unwrap();
        assert_eq!(&answer[2..], &lost[2..], "the peripheral repeats its unacknowledged answer");
        c.central_rx(ch1, &answer, s2);
        assert_eq!(c.peer_features, Some(FEATURES));
    }
}
