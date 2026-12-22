//! BLE on the world's radio medium (docs/world/bluetooth.md): peers that advertise
//! (beacons, iBeacons, sensors, a phone), heard by the device's receiver on the advertising
//! channels with an RSSI from the same medium as WiFi (positions, walls, path loss) and lost by
//! the SNR in a 1 MHz channel; the device's own advertising, heard by the world.
//!
//! The seam is the link layer's: a controller model asks which advertising PDUs (header and
//! payload, as on air without preamble, access address and CRC) arrive on a channel in a window
//! of emulated time, and what answers a SCAN_REQ. A register-level link controller (the C3/S3's
//! `esp_soc::ble::lc`) writes them into its receive descriptors; a packet-level controller
//! (`esp_soc::ble`) turns them into HCI advertising reports. The world knows no chip.
//!
//! Timing (Core v5.4 Vol 6 Part B 4.4.2.2): an advertiser's events are `advInterval` +
//! `advDelay` apart, the delay drawn from 0-10 ms (`Peer::event_before`); in each event it sends the PDU on 37, 38 and
//! 39 in turn. The gap between the channels (the PDU's airtime + 150 µs) is a **guess**: real
//! controllers take 0.3-1 ms. Whether a PDU arrives is a draw from (seed, peer, event, channel),
//! so asking twice or in other windows gives the same answer.
//!
//! Errors: the ESP32-S3 datasheet gives -97 dBm sensitivity for 1 Mbit/s (30.8 % PER for 37-byte
//! payloads, the spec's test condition) and -93.5 dBm for 2 Mbit/s (v2.2, table 6-13); over the
//! thermal noise of a 1 MHz receiver with a 7 dB noise figure (-107 dBm) that is 10 and 13.5 dB
//! SNR. Around it the BER falls two decades per dB, as for
//! WiFi (**guess**). Transmit powers are a peer's `tx=` (default 0 dBm, **guess** for a beacon).

use crate::capture::{self, BlePdu, Direction};
use crate::clock::{Clock, SplitMix64};
use crate::radio::{Medium, Pos, Track};
use std::collections::VecDeque;

pub mod link;
use link::{HostEvent, Link, Role};

/// The access address of every advertising channel PDU.
pub const ADV_ACCESS_ADDRESS: u32 = 0x8E89_BED6;
/// The CRC initialisation value of advertising channel PDUs (Vol 6 Part B 2.3, 3.1.1).
pub const ADV_CRC_INIT: u32 = 0x55_5555;
/// Advertising PDU types (Core v5.4 Vol 6 Part B 2.3).
pub const ADV_IND: u8 = 0;
pub const ADV_NONCONN_IND: u8 = 2;
pub const SCAN_REQ: u8 = 3;
pub const SCAN_RSP: u8 = 4;
pub const CONNECT_IND: u8 = 5;
pub const ADV_SCAN_IND: u8 = 6;

/// The SNR at which a 37-byte advertising payload is lost 30.8 % of the time, on LE 1M and 2M.
const SNR_THRESHOLD_DB: f64 = 10.0;
const SNR_THRESHOLD_2M_DB: f64 = 13.5;
/// The interframe space.
pub const T_IFS_US: u64 = 150;

/// The centre frequency of a BLE channel index (0-36 data, 37-39 advertising), in MHz.
pub fn channel_mhz(ch: u8) -> f64 {
    match ch { 37 => 2402.0, 38 => 2426.0, 39 => 2480.0, 0..=10 => 2404.0 + 2.0 * ch as f64, _ => 2428.0 + 2.0 * (ch as f64 - 11.0) }
}

/// Airtime of a PDU of `len` bytes (header included) on the 1M PHY: preamble 1, access address
/// 4, the PDU, CRC 3 bytes at 1 µs a bit.
pub fn airtime_us(len: usize) -> u64 { 8 * (1 + 4 + len as u64 + 3) }
/// Airtime on PHY `phy` (1: LE 1M; 2: LE 2M, a 2-byte preamble at 4 µs a byte, Vol 6 Part B 2.1).
pub fn airtime_phy_us(len: usize, phy: u8) -> u64 { if phy == 2 { 4 * (2 + 4 + len as u64 + 3) } else { airtime_us(len) } }

/// The AdvA and the AdvData of a connectable AUX_ADV_IND (an extended header with AdvMode 01
/// and AdvA, Vol 6 Part B 2.3.4), if `pdu` is one.
pub fn aux_adv_connectable(pdu: &[u8]) -> Option<([u8; 6], &[u8])> {
    if pdu.len() < 10 || pdu[0] & 15 != 7 || pdu[2] >> 6 != 1 { return None }
    let ext = (pdu[2] & 0x3f) as usize;
    if ext < 7 || pdu[3] & 1 == 0 || 3 + ext > pdu.len() { return None }
    Some((pdu[4..10].try_into().ok()?, &pdu[3 + ext..]))
}

/// The probability that a PDU of `len` bytes (header included) is lost at `snr_db` on LE 1M.
pub fn per(snr_db: f64, len: usize) -> f64 { per_phy(snr_db, len, 1) }
/// The same on PHY `phy` (1: LE 1M, 2: LE 2M).
pub fn per_phy(snr_db: f64, len: usize, phy: u8) -> f64 {
    let bits = 8.0 * (1 + 4 + len + 3) as f64;
    let ref_bits = 8.0 * (1 + 4 + 2 + 37 + 3) as f64;
    let at_threshold = -(1.0f64 - 0.308).ln() / ref_bits;
    let ber = (at_threshold * 10f64.powf(2.0 * (if phy == 2 { SNR_THRESHOLD_2M_DB } else { SNR_THRESHOLD_DB } - snr_db))).min(0.5);
    1.0 - (1.0 - ber).powf(bits)
}

/// A PDU on the air as the device's receiver gets it.
#[derive(Clone, Debug, PartialEq, emu_snap::Snap)]
pub struct Heard {
    /// header (2 bytes) and payload
    pub pdu: Vec<u8>,
    pub channel: u8,
    /// when its first bit (the preamble) began, emulated µs
    pub start_us: u64,
    pub rssi_dbm: i8,
    /// which peer sent it
    pub peer: usize,
}

/// One device in the world with a BLE radio.
#[derive(Clone, Debug, emu_snap::Snap)]
pub struct Peer {
    pub name: String,
    /// its address as on air (least significant byte first)
    pub addr: [u8; 6],
    /// a random (TxAdd 1) or public address
    pub random: bool,
    pub kind: Kind,
    pub at: Track,
    pub tx_dbm: f64,
    pub interval_us: u64,
    /// ADV_IND, ADV_NONCONN_IND or ADV_SCAN_IND
    pub pdu_type: u8,
    pub adv_data: Vec<u8>,
    pub scan_rsp: Vec<u8>,
    pub enabled: bool,
    /// the link's log-normal shadowing, drawn once (σ 5 dB, as the access point's)
    pub shadowing_db: f64,
    /// when it began to advertise
    start_us: u64,
    /// an advertising event's number and start, from which the later ones are found (`event_before`)
    reached: (u64, u64),
    id: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, emu_snap::Snap)]
pub enum Kind { Beacon, IBeacon, Sensor, Phone }

impl Peer {
    /// The advertising PDU: header (type, TxAdd, length) and AdvA + AdvData.
    pub fn adv_pdu(&self) -> Vec<u8> { pdu(self.pdu_type, self.random, &self.addr, &self.adv_data) }
    pub fn scan_rsp_pdu(&self) -> Vec<u8> { pdu(SCAN_RSP, self.random, &self.addr, &self.scan_rsp) }
    /// The channel gap within an advertising event.
    fn hop_us(&self) -> u64 { airtime_us(2 + 6 + self.adv_data.len()) + T_IFS_US }
    /// `advDelay` before advertising event `k`: 0-10 ms, a draw from (seed, peer, event).
    fn delay_us(&self, k: u64, seed: u64) -> u64 {
        SplitMix64::new(seed ^ self.id.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ k.wrapping_mul(0xd1b5_4a32_d192_ed03)).below(10_001)
    }
    /// The advertising events from about a second before `at_us` on: the first one's number and start, no later than
    /// `at_us` unless it is the first of all. An event starts `advInterval` + `advDelay` after the
    /// last, so the delays add up and no scanner stays in step with an advertiser. Only the place
    /// reached is kept (`reached`, a second back, as windows on three channels overlap): an earlier
    /// time walks again from the first event and finds the same ones.
    fn event_before(&mut self, at_us: u64, seed: u64) -> (u64, u64) {
        if self.reached.1 == 0 || self.reached.1 + 10_000 > at_us { self.reached = (0, self.start_us + self.delay_us(0, seed)); }
        loop {
            let (k, t) = self.reached;
            let next = t + self.interval_us + self.delay_us(k + 1, seed);
            if next + 1_000_000 > at_us { return (k, t); }
            self.reached = (k + 1, next);
        }
    }
}

fn pdu(kind: u8, random: bool, addr: &[u8; 6], data: &[u8]) -> Vec<u8> {
    let mut p = vec![kind | if random { 0x40 } else { 0 }, (6 + data.len()) as u8];
    p.extend_from_slice(addr);
    p.extend_from_slice(data);
    p
}

/// The secondary PHY an ADV_EXT_IND's AuxPtr names (Vol 6 Part B 2.3.4.5: 0 LE 1M, 1 LE 2M).
fn ext_aux_phy(pdu: &[u8]) -> Option<u8> {
    if pdu.len() < 4 || pdu[0] & 15 != 7 || pdu[2] & 0x3f == 0 { return None }
    let flags = pdu[3];
    if flags & 0x10 == 0 { return None }
    let mut at = 4;
    for (bit, len) in [(1, 6), (2, 6), (4, 1), (8, 2)] { if flags & bit != 0 { at += len } }
    let b = *pdu.get(at + 2)?;
    Some(if b >> 5 == 1 { 2 } else { 1 })
}

/// AD structures: flags, then `fields`.
fn ad(fields: &[(u8, &[u8])]) -> Vec<u8> {
    let mut v = vec![2, 1, 6];
    for (t, d) in fields { v.push(d.len() as u8 + 1); v.push(*t); v.extend_from_slice(d); }
    v
}

fn parse_hex(s: &str) -> Result<Vec<u8>, String> {
    let s: String = s.chars().filter(|c| *c != '-' && *c != ':').collect();
    if s.len() % 2 != 0 { return Err(format!("{s}: hexadecimal bytes")); }
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).map_err(|_| format!("{s}: hexadecimal bytes"))).collect()
}

/// The air as a BLE controller model sees it.
pub trait BleAir {
    /// The advertising PDUs a receiver on `channel` takes in from `from_us` until `to_us`.
    fn ble_heard(&mut self, channel: u8, from_us: u64, to_us: u64) -> Vec<Heard>;
    /// The answer of the sender of a heard PDU (`Heard::peer`) to the device's SCAN_REQ that
    /// ended at `now_us`.
    fn ble_scan_request(&mut self, peer: usize, channel: u8, now_us: u64) -> Option<Heard>;
    /// The device sends an advertising PDU (header and payload) on `channel` at `now_us`.
    fn ble_device_tx(&mut self, channel: u8, pdu: &[u8], now_us: u64);
    /// The RSSI of the central connected to the device, if the world placed one.
    fn ble_central_rssi(&mut self, _now_us: u64) -> Option<f64> { None }
    /// The device's radio is on BLE from `from_us` to `to_us`: a scan window (`scan`) or an
    /// advertising event. WiFi frames for the device are not received meanwhile (coexistence).
    fn ble_radio(&mut self, _from_us: u64, _to_us: u64, _scan: bool) {}
    /// Whether the device's radio was on BLE from `from_us` to `to_us`, so that a PDU on the air
    /// then reached the receiver: the coexistence arbiter may have given it to WiFi.
    fn ble_granted(&mut self, _from_us: u64, _to_us: u64) -> bool { true }
    /// The device sent the connectable advertising PDU `pdu` on `channel`, its last bit at
    /// `end_us`, and listens T_IFS later: what it hears then (a CONNECT_IND of the world's
    /// central).
    fn ble_adv_response(&mut self, _channel: u8, _pdu: &[u8], _end_us: u64) -> Option<Heard> { None }
    /// In a connection the device listens on data channel `channel` from `from_us` until
    /// `to_us`: the PDU of the other end (the world's central, or a world peripheral the device
    /// connected to) that begins in the window and reaches it.
    fn ble_conn_rx(&mut self, _channel: u8, _from_us: u64, _to_us: u64) -> Option<Heard> { None }
    /// The device sends a data channel PDU (header and payload) on `channel`, beginning at `start_us`.
    fn ble_conn_tx(&mut self, _channel: u8, _pdu: &[u8], _start_us: u64) {}
    /// The host of the world's central (the phone's GATT client): connect to the device at its
    /// next connectable advertising, send an L2CAP frame, take what the link reports.
    fn ble_host_connect(&mut self) {}
    fn ble_host_send(&mut self, _cid: u16, _payload: &[u8]) {}
    fn ble_host_poll(&mut self, _now_us: u64) -> Option<HostEvent> { None }
}

/// An empty world: nothing is heard, nothing answers.
#[derive(emu_snap::Snap)]
pub struct NoAir;
impl BleAir for NoAir {
    fn ble_radio(&mut self, _: u64, _: u64, _: bool) {}
    fn ble_heard(&mut self, _: u8, _: u64, _: u64) -> Vec<Heard> { Vec::new() }
    fn ble_scan_request(&mut self, _: usize, _: u8, _: u64) -> Option<Heard> { None }
    fn ble_device_tx(&mut self, _: u8, _: &[u8], _: u64) {}
}

/// The BLE side of the world: its peers, and what it heard of the device.
#[derive(Default, emu_snap::Snap)]
pub struct Ble {
    pub peers: Vec<Peer>,
    seed: u64,
    shadowing: Option<SplitMix64>,
    /// where the phone that connects to the device stands (`ble central at X,Y`), if placed
    pub central: Option<Track>,
    /// `--debug ble`: print what the world hears of the device
    pub log: bool,
    /// the device's last advertising PDU and when it was last heard, for the host's view
    pub device_adv: Option<(Vec<u8>, u64)>,
    /// advertising PDUs the device sent and the world received, scan requests answered
    pub device_pdus: u64,
    pub scan_responses: u64,
    /// coexistence: the share of each scan window the radio gives BLE (`coex ble=P`; None: the
    /// default), and the stretches it is on BLE
    pub coex_share: Option<f64>,
    radio: std::collections::VecDeque<(u64, u64)>,
    /// the stretches the radio was WiFi's (the station associated and awake), the open one's start
    wifi: std::collections::VecDeque<(u64, u64)>,
    wifi_since: Option<u64>,
    /// the central's link to the device (the link layer of `link`), and whether its host asked
    /// to connect
    pub central_link: Option<Link>,
    central_connect: bool,
    /// the central's connection interval, in 1.25 ms (`ble central ... interval=MS`)
    pub central_interval: Option<u16>,
    /// what the central's host is told outside a link (the device's connectable advertising)
    host_events: VecDeque<HostEvent>,
    /// links of world peripherals the device connected to: the peer, its link, its GATT server
    pub peer_links: Vec<(usize, Link, link::GattServer)>,
    /// draws for access addresses, CRC initialisation values and hop increments
    conn_rng: Option<SplitMix64>,
    /// the advertising PDU the central's host was last told of
    told_host: Option<Vec<u8>>,
    /// the secondary PHY the device's last ADV_EXT_IND pointed to (its AuxPtr), 1 or 2
    aux_phy: u8,
    /// connections made and data channel PDUs exchanged, for the host's view and tests
    pub connections: u64,
}

/// The share of a BLE scan window the device's radio spends on BLE rather than WiFi when `coex
/// ble=P` asks for a fixed one. By default the share follows the device's own arbiter instead:
/// ESP-IDF's coexistence divides time into WiFi and BLE slices and puts the station into power
/// save for the BLE ones (`pm_coex_*` in libpp, driven by the MAC's TBTT interrupt), so the radio
/// is WiFi's while the station is associated and awake and BLE's otherwise (**guess**: the
/// arbiter's grants by priority within a slice, `coex_core_request` and the hardware behind it,
/// are not modelled: a BLE scan gets nothing in a WiFi slice and everything in its own).
pub const COEX_SCAN_SHARE: f64 = 0.5;

impl Ble {
    pub fn set_clock(&mut self, clock: &Clock) {
        self.seed = clock.seed ^ 0xb1e0_b1e0;
        self.shadowing = Some(clock.stream(5, "ble-shadowing"));
        self.conn_rng = Some(clock.stream(5, "ble-connections"));
    }
    fn shadowing_draw(&mut self) -> f64 {
        let rng = self.shadowing.get_or_insert_with(|| Clock::default().stream(5, "ble-shadowing"));
        let (u1, u2) = ((rng.next_u64() >> 11) as f64 / (1u64 << 53) as f64, (rng.next_u64() >> 11) as f64 / (1u64 << 53) as f64);
        5.0 * (-2.0 * u1.max(1e-12).ln()).sqrt() * (2.0 * std::f64::consts::PI * u2).cos()
    }
    pub fn peer_named(&mut self, name: &str) -> Option<&mut Peer> { self.peers.iter_mut().find(|p| p.name == name) }

    /// What `track` hears from the device, or the device from `track`: RSSI with `shadowing_db`.
    pub fn rssi_dbm(medium: &Medium, track: &Track, tx_dbm: f64, shadowing_db: f64, now_us: u64) -> f64 {
        tx_dbm - medium.path_loss_unshadowed_db(track, now_us) - shadowing_db
    }

    /// The advertising PDUs the device's receiver, listening on `channel` from `from_us` until
    /// `to_us`, takes in (those that begin in the window and end before it closes), in time order.
    pub fn heard(&mut self, medium: &Medium, channel: u8, from_us: u64, to_us: u64) -> Vec<Heard> {
        let mut out = Vec::new();
        if !(37..=39).contains(&channel) || to_us <= from_us { return out; }
        let (seed, links) = (self.seed, &self.peer_links);
        for (i, p) in self.peers.iter_mut().enumerate().filter(|(i, p)| p.enabled && p.interval_us > 0 && !links.iter().any(|(j, _, _)| j == i)) {
            let offset = (channel - 37) as u64 * p.hop_us();
            let (mut k, mut start) = p.event_before(from_us, seed);
            loop {
                let t = start + offset;
                if t >= to_us { break; }
                let pdu = p.adv_pdu();
                if t >= from_us && t + airtime_us(pdu.len()) <= to_us && t >= p.start_us {
                    let rssi = Self::rssi_dbm(medium, &p.at, p.tx_dbm, p.shadowing_db, t);
                    let snr = rssi - medium.noise_narrow_dbm(channel_mhz(channel), 1.0, t);
                    let draw = SplitMix64::new(seed ^ 0x5eed ^ p.id.rotate_left(29) ^ k.wrapping_mul(0x2545_f491_4f6c_dd1d) ^ channel as u64).next_u64();
                    if (draw >> 11) as f64 / (1u64 << 53) as f64 >= per(snr, pdu.len()) {
                        out.push(Heard { pdu, channel, start_us: t, rssi_dbm: rssi.round().clamp(-127.0, 20.0) as i8, peer: i });
                    }
                }
                k += 1;
                start += p.interval_us + p.delay_us(k, seed);
            }
        }
        out.sort_by_key(|h| h.start_us);
        out
    }

    /// The scan response of `peer` to a SCAN_REQ the device sent at `now_us` (ending then), if
    /// the peer is scannable, the request reached it and the response reaches the device.
    pub fn scan_request(&mut self, medium: &mut Medium, peer: usize, channel: u8, now_us: u64) -> Option<Heard> {
        let p = self.peers.get(peer)?;
        if !matches!(p.pdu_type & 15, ADV_IND | ADV_SCAN_IND) { return None; }
        let rssi = Self::rssi_dbm(medium, &p.at, p.tx_dbm, p.shadowing_db, now_us);
        let noise = medium.noise_narrow_dbm(channel_mhz(channel), 1.0, now_us);
        let req_len = 2 + 12;
        let rsp = p.scan_rsp_pdu();
        // the device's own transmit power is taken as the peer's (a symmetric link)
        if medium.uniform() < per(rssi - noise, req_len) || medium.uniform() < per(rssi - noise, rsp.len()) { return None; }
        self.scan_responses += 1;
        Some(Heard { pdu: rsp, channel, start_us: now_us + T_IFS_US, rssi_dbm: rssi.round().clamp(-127.0, 20.0) as i8, peer })
    }

    /// The PHY of an advertising channel PDU on `channel`: the secondary channels' is the one the
    /// device's ADV_EXT_IND pointed to.
    fn adv_phy(&self, channel: u8) -> u8 { if channel < 37 { self.aux_phy.max(1) } else { 1 } }
    /// An advertising channel PDU the device took in, for the captured air.
    pub(crate) fn capture_adv(&self, h: &Heard) {
        capture::ble(BlePdu { at_us: h.start_us, dir: Direction::ToDevice, channel: h.channel, phy: self.adv_phy(h.channel), access_address: ADV_ACCESS_ADDRESS,
                              crc_init: ADV_CRC_INIT, from_central: None, rssi_dbm: h.rssi_dbm }, &h.pdu);
    }

    /// The device's radio goes to BLE from `from_us` to `to_us`: all of an advertising event,
    /// the coexistence share of a scan window.
    pub fn radio(&mut self, from_us: u64, to_us: u64, scan: bool) {
        let to = match (scan, self.coex_share) { (true, Some(share)) => from_us + ((to_us - from_us) as f64 * share) as u64, _ => to_us };
        if to <= from_us { return; }
        while self.radio.front().is_some_and(|&(_, e)| e + 1_000_000 < from_us) { self.radio.pop_front(); }
        if self.radio.len() < 4096 { self.radio.push_back((from_us, to)); }
    }
    /// Whether the radio was on BLE at some time in [from_us, to_us): in a BLE window that the
    /// arbiter did not give to WiFi.
    pub fn radio_busy(&self, from_us: u64, to_us: u64) -> bool {
        self.radio.iter().any(|&(s, e)| s < to_us && from_us < e) && (self.coex_share.is_some() || !self.wifi_held(from_us, to_us))
    }
    /// The station became associated and awake (`on`) or dozes or left at `now_us`.
    pub fn wifi_radio(&mut self, now_us: u64, on: bool) {
        match (on, self.wifi_since) {
            (true, None) => self.wifi_since = Some(now_us),
            (false, Some(since)) => {
                self.wifi_since = None;
                while self.wifi.front().is_some_and(|&(_, e)| e + 1_000_000 < now_us) { self.wifi.pop_front(); }
                if self.wifi.len() < 4096 && now_us > since { self.wifi.push_back((since, now_us)); }
            }
            _ => {}
        }
    }
    /// Whether the radio was WiFi's at some time in [from_us, to_us).
    fn wifi_held(&self, from_us: u64, to_us: u64) -> bool {
        self.wifi_since.is_some_and(|s| s < to_us) || self.wifi.iter().any(|&(s, e)| s < to_us && from_us < e)
    }
    /// Whether a PDU from `from_us` to `to_us` reached the device's BLE receiver: with a fixed
    /// share (`coex ble=P`) always, else when the arbiter had not given the radio to WiFi.
    pub fn granted(&self, from_us: u64, to_us: u64) -> bool { self.coex_share.is_some() || !self.wifi_held(from_us, to_us) }

    /// The RSSI between the central (`ble central at X,Y`, a phone at 0 dBm) and the device.
    pub fn central_rssi(&self, medium: &Medium, now_us: u64) -> Option<f64> {
        self.central.as_ref().map(|c| Self::rssi_dbm(medium, c, 0.0, 0.0, now_us))
    }

    /// The device sent an advertising PDU on `channel` at `now_us`.
    pub fn device_tx(&mut self, medium: Option<&mut Medium>, channel: u8, pdu: &[u8], now_us: u64) {
        if capture::on() {
            capture::ble(BlePdu { at_us: now_us, dir: Direction::FromDevice, channel, phy: self.adv_phy(channel), access_address: ADV_ACCESS_ADDRESS,
                                  crc_init: ADV_CRC_INIT, from_central: None, rssi_dbm: 0 }, pdu);
        }
        if pdu.first().is_some_and(|h| h & 15 == CONNECT_IND) {
            if let Some(m) = medium { self.device_connects(m, channel, pdu, now_us); }
            return;
        }
        self.device_pdus += 1;
        if let Some(phy) = ext_aux_phy(pdu) { self.aux_phy = phy; }
        let new = self.device_adv.as_ref().is_none_or(|(p, _)| p != pdu);
        if self.log && new {
            eprintln!("[ble-world] {} us: the device advertises on {channel}: {}", now_us, describe(pdu));
        }
        // the central's host learns of the device's connectable advertising (again after a link)
        let data = if pdu.len() >= 8 && pdu[0] & 15 == ADV_IND { Some(&pdu[8..]) } else if channel < 37 { aux_adv_connectable(pdu).map(|(_, d)| d) } else { None };
        if let Some(data) = data.filter(|_| self.central.is_some() && self.central_link.is_none() && self.told_host.as_deref() != Some(pdu) && self.host_events.len() < 16) {
            self.told_host = Some(pdu.to_vec());
            self.host_events.push_back(HostEvent::Advertising(data.to_vec()));
        }
        self.device_adv = Some((pdu.to_vec(), now_us));
    }

    /// Whether a PDU of `len` bytes between the device and something with `rssi` dBm gets
    /// through on `channel` at `at_us` (the SNR in a 1 MHz channel, a draw from the medium).
    fn link_ok(medium: &mut Medium, rssi: f64, channel: u8, phy: u8, len: usize, at_us: u64) -> bool {
        let snr = rssi - medium.noise_narrow_dbm(channel_mhz(channel), 1.0, at_us);
        medium.uniform() >= per_phy(snr, len, phy)
    }
    fn draw(&mut self) -> u64 { self.conn_rng.get_or_insert_with(|| Clock::default().stream(5, "ble-connections")).next_u64() }

    /// The device's advertising PDU on `channel` ended at `end_us`: the world's central, asked
    /// to connect and in reach, answers a connectable one with a CONNECT_IND T_IFS later.
    pub fn adv_response(&mut self, medium: &mut Medium, channel: u8, pdu: &[u8], end_us: u64) -> Option<Heard> {
        if !self.central_connect || self.central_link.is_some() || pdu.len() < 8 { return None }
        // a connectable ADV_IND, or a connectable AUX_ADV_IND on a secondary channel: answered
        // by an AUX_CONNECT_REQ (the CONNECT_IND's format) on its PHY, and the link uses CSA #2
        // (Vol 6 Part B 2.3.3.1, 4.5.8.1)
        let (adv_a, aux) = if pdu[0] & 15 == ADV_IND { (pdu[2..8].try_into().unwrap(), false) }
                           else if channel < 37 { (aux_adv_connectable(pdu)?.0, true) } else { return None };
        let phy = if aux { self.aux_phy.max(1) } else { 1 };
        let rssi = self.central_rssi(medium, end_us)?;
        let start = end_us + T_IFS_US;
        if !self.granted(start, start + airtime_phy_us(36, phy)) || !Self::link_ok(medium, rssi, channel, phy, pdu.len(), end_us) || !Self::link_ok(medium, rssi, channel, phy, 36, start) { return None }
        // the link's parameters (Vol 6 Part B 2.3.3.1): a valid random access address, a random
        // CRC initialisation value and hop increment (5-16), all 37 data channels, WinSize 2 and
        // WinOffset 0, a 30 ms interval (**guess**: what phones pick varies, 7.5-50 ms), no
        // latency, a 5 s supervision timeout, 31-50 ppm; ChSel when the advertiser set it
        let access_address = loop { let a = self.draw() as u32; if link::valid_access_address(a) { break a } };
        let (crc_init, hop) = ((self.draw() & 0xff_ffff) as u32, 5 + (self.draw() % 12) as u8);
        let params = link::ConnParams { access_address, crc_init, win_size: 2, win_offset: 0, interval: self.central_interval.unwrap_or(24), latency: 0,
                                        timeout: 500, channel_map: [0xff, 0xff, 0xff, 0xff, 0x1f], hop, sca: 5, csa2: aux || pdu[0] & 0x20 != 0, phy, aux };
        let mut connect = params.connect_ind(&CENTRAL_ADDRESS, true, &adv_a, pdu[0] & 0x40 != 0);
        // ChSel is reserved in an AUX_CONNECT_REQ
        if aux { connect[0] &= !0x20; }
        if self.log {
            eprintln!("[ble-world] {} us: the central sends CONNECT_IND on {channel} to {}: access address {:08x}, interval {} x 1.25 ms, hop {hop}, CSA #{}",
                      start, addr_str(&adv_a), access_address, params.interval, if params.csa2 { 2 } else { 1 });
        }
        // the phone's clock runs off the device's (**guess** at the spread: within ±20 ppm, inside
        // the 31-50 ppm it declares)
        let drift = (self.draw() % 41) as i32 - 20;
        self.central_link = Some(Link::new(Role::Central, params, start + airtime_phy_us(36, phy)).with_drift(drift));
        self.central_connect = false;
        self.connections += 1;
        Some(Heard { pdu: connect, channel, start_us: start, rssi_dbm: rssi.round().clamp(-127.0, 20.0) as i8, peer: usize::MAX })
    }

    /// The device, initiating, sent a CONNECT_IND: a world peer it addresses that was
    /// advertising connectably and hears it becomes the peripheral of a link.
    fn device_connects(&mut self, medium: &mut Medium, channel: u8, pdu: &[u8], start_us: u64) {
        let Some((_, adv_a, mut params)) = link::ConnParams::parse(pdu) else { return };
        // a peripheral does not enter a connection on fewer than two data channels (NimBLE
        // `ble_ll_conn_periph_start`); the device's link layer then finds no answer and gives up
        if params.used_channels() < 2 { return }
        // Algorithm #2 only if the advertiser set ChSel too (Vol 6 Part B 4.5.8.1); the world's
        // peers do not
        params.csa2 = false;
        let Some(i) = self.peers.iter().position(|p| p.addr == adv_a && p.enabled && p.pdu_type & 15 == ADV_IND) else { return };
        if self.peer_links.iter().any(|(j, _, _)| *j == i) { return }
        let p = &self.peers[i];
        let rssi = Self::rssi_dbm(medium, &p.at, p.tx_dbm, p.shadowing_db, start_us);
        if !Self::link_ok(medium, rssi, channel, 1, pdu.len(), start_us) { return }
        let service = match p.kind {
            // the heart-rate sensor: Heart Rate service, Body Sensor Location (1: chest)
            Kind::Sensor => Some((0x180d, 0x2a38, vec![1])),
            _ => None,
        };
        if self.log { eprintln!("[ble-world] {} us: the device connects to {} on {channel}", start_us, p.name); }
        let server = link::GattServer::new(&p.name, service);
        let drift = (self.draw() % 41) as i32 - 20;
        self.peer_links.push((i, Link::new(Role::Peripheral, params, start_us + airtime_us(pdu.len())).with_drift(drift), server));
        self.connections += 1;
    }

    /// The device listens on data channel `channel` from `from_us` until `to_us`.
    pub fn conn_rx(&mut self, medium: &mut Medium, channel: u8, from_us: u64, to_us: u64) -> Option<Heard> {
        let central = self.central.clone();
        if let (Some(l), Some(track)) = (&mut self.central_link, central) {
            if let Some((start, ch, pdu)) = l.central_tx(from_us, to_us) {
                let rssi = Self::rssi_dbm(medium, &track, 0.0, 0.0, start);
                if capture::on() { l.capture(Direction::ToDevice, ch, &pdu, start, rssi); }
                let (phy, end) = (l.params.phy, start + l.airtime_us(pdu.len()));
                let heard = ch == channel && self.granted(start, end) && Self::link_ok(medium, rssi, ch, phy, pdu.len(), start);
                if heard { return Some(Heard { pdu, channel, start_us: start, rssi_dbm: rssi.round().clamp(-127.0, 20.0) as i8, peer: usize::MAX }) }
            }
        }
        for k in 0..self.peer_links.len() {
            let (i, l, _) = &mut self.peer_links[k];
            l.peripheral_advance(from_us);
            if let Some((start, pdu)) = l.peripheral_tx(channel, from_us, to_us) {
                let p = &self.peers[*i];
                let (peer, rssi) = (*i, Self::rssi_dbm(medium, &p.at, p.tx_dbm, p.shadowing_db, start));
                if capture::on() { l.capture(Direction::ToDevice, channel, &pdu, start, rssi); }
                let (phy, end) = (l.params.phy, start + l.airtime_us(pdu.len()));
                if self.granted(start, end) && Self::link_ok(medium, rssi, channel, phy, pdu.len(), start) {
                    return Some(Heard { pdu, channel, start_us: start, rssi_dbm: rssi.round().clamp(-127.0, 20.0) as i8, peer });
                }
            }
        }
        self.serve_peers();
        None
    }

    /// The device sent a data channel PDU on `channel` at `start_us`.
    pub fn conn_tx(&mut self, medium: &mut Medium, channel: u8, pdu: &[u8], start_us: u64) {
        let central = self.central.clone();
        if let (Some(l), Some(track)) = (&mut self.central_link, central) {
            let rssi = Self::rssi_dbm(medium, &track, 0.0, 0.0, start_us);
            if capture::on() { l.capture(Direction::FromDevice, channel, pdu, start_us, rssi); }
            if Self::link_ok(medium, rssi, channel, l.params.phy, pdu.len(), start_us) { l.central_rx(channel, pdu, start_us); }
        }
        for k in 0..self.peer_links.len() {
            let i = self.peer_links[k].0;
            let p = &self.peers[i];
            let rssi = Self::rssi_dbm(medium, &p.at, p.tx_dbm, p.shadowing_db, start_us);
            if capture::on() { self.peer_links[k].1.capture(Direction::FromDevice, channel, pdu, start_us, rssi); }
            if Self::link_ok(medium, rssi, channel, self.peer_links[k].1.params.phy, pdu.len(), start_us) { self.peer_links[k].1.peripheral_rx(channel, pdu, start_us); }
        }
        self.serve_peers();
    }

    /// The world peripherals' hosts: their GATT servers answer, closed links end.
    fn serve_peers(&mut self) {
        for (_, l, server) in &mut self.peer_links {
            while let Some(e) = l.events.pop_front() {
                if let HostEvent::L2cap(4, req) = e { if let Some(a) = server.request(&req) { l.send_l2cap(4, &a); } }
            }
        }
        let log = self.log;
        self.peer_links.retain(|(i, l, _)| {
            if let (Some(reason), true) = (l.closed, log) { eprintln!("[ble-world] the device's link to peer {i} ended: reason 0x{reason:02x}"); }
            l.closed.is_none()
        });
    }

    /// The central's host asks to connect to the device.
    pub fn host_connect(&mut self) { if self.central_link.is_none() { self.central_connect = true; } }
    pub fn host_send(&mut self, cid: u16, payload: &[u8]) { if let Some(l) = &mut self.central_link { l.send_l2cap(cid, payload); } }
    /// What the central's link reports to its host, up to `now_us` (a silent device times out).
    pub fn host_poll(&mut self, now_us: u64) -> Option<HostEvent> {
        if let Some(e) = self.host_events.pop_front() { return Some(e) }
        let l = self.central_link.as_mut()?;
        l.central_advance(now_us);
        let e = l.events.pop_front();
        if l.closed.is_some() && l.events.is_empty() {
            if self.log { eprintln!("[ble-world] {} us: the central's link ended: reason 0x{:02x} after {} PDUs sent, {} received", now_us, l.closed.unwrap(), l.sent, l.received); }
            self.central_link = None;
            self.told_host = None;
        }
        e
    }

    /// A `ble ...` scenario command (the words after `ble`):
    ///
    /// - `NAME beacon|ibeacon|sensor|phone [at X,Y] [tx=DBM] [interval=MS] [name=S] [uuid=HEX]
    ///   [major=N] [minor=N] [data=HEX] [rsp=HEX] [addr=HEX] [shadowing=DB]`: a new peer,
    ///   advertising from now (the link's shadowing is drawn from the seed unless given);
    /// - `NAME at X,Y`, `NAME off`, `NAME on`;
    /// - `central at X,Y [interval=MS]`: where the phone that connects to the device stands, and the
    ///   connection interval it asks for (default 30 ms).
    pub fn command(&mut self, w: &[&str], medium: &Medium, now_us: u64) -> Result<String, String> {
        let point = |s: &str| -> Result<Pos, String> {
            let (x, y) = s.split_once(',').ok_or_else(|| format!("{s}: expected X,Y in metres"))?;
            Ok(Pos::new(x.parse().map_err(|_| format!("{x}: not a number"))?, y.parse().map_err(|_| format!("{y}: not a number"))?))
        };
        let device = medium.device.pos(now_us);
        match w {
            ["central", "at", p, rest @ ..] => {
                let pos = point(p)?;
                for a in rest {
                    match a.split_once('=') {
                        // the connection interval it asks for, 7.5 ms to 4 s in 1.25 ms steps (Vol 6 Part B 4.5.1)
                        Some(("interval", v)) => {
                            let ms: f64 = v.trim_end_matches("ms").parse().map_err(|_| format!("{v}: ms"))?;
                            if !(7.5..=4000.0).contains(&ms) { return Err("interval= is 7.5 ms to 4 s".into()) }
                            self.central_interval = Some((ms / 1.25).round() as u16);
                        }
                        _ => return Err(format!("{a}?")),
                    }
                }
                self.central = Some(Track::at(pos));
                Ok(format!("the central at {},{}", pos.x, pos.y))
            }
            [name, "off"] => { self.peer_named(name).ok_or_else(|| format!("no BLE peer {name}"))?.enabled = false; Ok(format!("{name} stops advertising")) }
            [name, "on"] => {
                let p = self.peer_named(name).ok_or_else(|| format!("no BLE peer {name}"))?;
                p.enabled = true; p.start_us = now_us;
                Ok(format!("{name} advertises"))
            }
            [name, "at", p] => {
                let pos = point(p)?;
                self.peer_named(name).ok_or_else(|| format!("no BLE peer {name}"))?.at.move_to(pos, 0.0, now_us);
                Ok(format!("{name} at {},{}", pos.x, pos.y))
            }
            [name, kind, args @ ..] => {
                if self.peers.iter().any(|p| p.name == *name) { return Err(format!("BLE peer {name} exists")); }
                let kind = match *kind { "beacon" => Kind::Beacon, "ibeacon" => Kind::IBeacon, "sensor" => Kind::Sensor, "phone" => Kind::Phone, k => return Err(format!("{k}: beacon, ibeacon, sensor or phone")) };
                let id = self.peers.len() as u64 + 1;
                let mut pos = Pos { x: device.x + 1.0, y: device.y, floor: device.floor };
                let (mut tx, mut interval_ms, mut label) = (0.0f64, 100.0f64, name.to_string());
                let (mut uuid, mut major, mut minor, mut data, mut rsp) = (vec![0xe2, 0xc5, 0x6d, 0xb5, 0xdf, 0xfb, 0x48, 0xd2, 0xb0, 0x60, 0xd0, 0xf5, 0xa7, 0x10, 0x96, 0xe0], 1u16, id as u16, None, None);
                // a static random address (two top bits set), unique per peer
                let mut addr = [id as u8, 0x00, 0xb1, 0xe5, 0x4d, 0xc0];
                let mut shadowing = None;
                let mut it = args.iter();
                while let Some(a) = it.next() {
                    let (k, v) = a.split_once('=').unwrap_or((a, ""));
                    match k {
                        "shadowing" => shadowing = Some(v.trim_end_matches("dB").parse::<f64>().map_err(|_| format!("{v}: dB"))?),
                        "at" => pos = point(it.next().ok_or("at X,Y")?)?,
                        "tx" => tx = v.trim_end_matches("dBm").parse().map_err(|_| format!("{v}: dBm"))?,
                        "interval" => interval_ms = v.trim_end_matches("ms").parse().map_err(|_| format!("{v}: ms"))?,
                        "name" => label = v.to_string(),
                        "uuid" => { uuid = parse_hex(v)?; if uuid.len() != 16 { return Err("uuid= takes 16 bytes".into()); } }
                        "major" => major = v.parse().map_err(|_| format!("{v}: 0-65535"))?,
                        "minor" => minor = v.parse().map_err(|_| format!("{v}: 0-65535"))?,
                        "data" => data = Some(parse_hex(v)?),
                        "rsp" => rsp = Some(parse_hex(v)?),
                        "addr" => { let b = parse_hex(v)?; addr = b.iter().rev().copied().collect::<Vec<_>>().try_into().map_err(|_| "addr= takes six bytes")?; }
                        _ => return Err(format!("{a}?")),
                    }
                }
                if !(20.0..=10_485_759.375).contains(&interval_ms) { return Err("interval= is 20 ms to 10485 s".into()); }
                let (pdu_type, adv_data, scan_rsp) = match kind {
                    Kind::Beacon => (ADV_NONCONN_IND, ad(&[(9, label.as_bytes())]), Vec::new()),
                    Kind::IBeacon => {
                        // Apple's iBeacon: company 0x004c, type 0x02, length 0x15, UUID, major, minor (big-endian), measured power at 1 m
                        let mut m = vec![0x4c, 0x00, 0x02, 0x15];
                        m.extend_from_slice(&uuid);
                        m.extend_from_slice(&major.to_be_bytes());
                        m.extend_from_slice(&minor.to_be_bytes());
                        m.push((tx - 41.0).round() as i8 as u8);   // RSSI at 1 m: 40 dB of free-space loss at 2.4 GHz and 1 dB of margin
                        (ADV_NONCONN_IND, ad(&[(0xff, &m)]), Vec::new())
                    }
                    // a heart-rate sensor: Heart Rate service 0x180d, its name in the scan response
                    Kind::Sensor => (ADV_IND, ad(&[(3, &[0x0d, 0x18])]), { let mut r = vec![label.len() as u8 + 1, 9]; r.extend_from_slice(label.as_bytes()); r }),
                    // a phone running a BLE serial app: Nordic UART service, its name in the scan response
                    Kind::Phone => (ADV_IND, ad(&[(7, &[0x9e, 0xca, 0xdc, 0x24, 0x0e, 0xe5, 0xa9, 0xe0, 0x93, 0xf3, 0xa3, 0xb5, 0x01, 0x00, 0x40, 0x6e])]),
                                    { let mut r = vec![label.len() as u8 + 1, 9]; r.extend_from_slice(label.as_bytes()); r }),
                };
                let adv_data = data.unwrap_or(adv_data);
                let scan_rsp = rsp.unwrap_or(scan_rsp);
                if adv_data.len() > 31 || scan_rsp.len() > 31 { return Err("advertising data and scan response hold 31 bytes".into()); }
                let drawn = self.shadowing_draw();
                let shadowing_db = shadowing.unwrap_or(drawn);
                self.peers.push(Peer { name: name.to_string(), addr, random: true, kind, at: Track::at(pos), tx_dbm: tx, interval_us: (interval_ms * 1000.0) as u64,
                                       pdu_type, adv_data, scan_rsp, enabled: true, shadowing_db, start_us: now_us, reached: (0, 0), id });
                let p = self.peers.last().unwrap();
                Ok(format!("{name}: {:?} {} at {},{}, {} dBm every {} ms, {:.0} dBm at the device", kind, addr_str(&p.addr), pos.x, pos.y, tx, interval_ms,
                           Self::rssi_dbm(medium, &p.at, tx, shadowing_db, now_us)))
            }
            _ => Err("ble NAME beacon|ibeacon|sensor|phone [at X,Y] [tx=DBM] [interval=MS] ..., ble NAME at X,Y|off|on, ble central at X,Y [interval=MS]".into()),
        }
    }

    /// The peers for the host: a JSON array.
    pub fn host_state(&self, medium: Option<&Medium>, now_us: u64) -> String {
        let peers: Vec<String> = self.peers.iter().map(|p| {
            let at = p.at.pos(now_us);
            let rssi = medium.map_or(String::from("null"), |m| format!("{:.0}", Self::rssi_dbm(m, &p.at, p.tx_dbm, p.shadowing_db, now_us)));
            format!("{{\"name\":\"{}\",\"kind\":\"{:?}\",\"addr\":\"{}\",\"on\":{},\"rssi\":{rssi},\"at\":[{:.2},{:.2},{}]}}",
                    crate::json_escape(&p.name), p.kind, addr_str(&p.addr), p.enabled, at.x, at.y, at.floor)
        }).collect();
        format!("[{}]", peers.join(","))
    }
}

/// The central's address on air: a static random address (the two top bits set).
pub const CENTRAL_ADDRESS: [u8; 6] = [0x01, 0x00, 0xce, 0x4e, 0x7a, 0xc0];

/// An address as written (most significant byte first).
pub fn addr_str(a: &[u8; 6]) -> String { a.iter().rev().map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(":") }

/// An advertising PDU in words, for logs.
pub fn describe(pdu: &[u8]) -> String {
    if pdu.len() < 8 { return format!("short PDU {pdu:02x?}"); }
    let kind = match pdu[0] & 15 { 0 => "ADV_IND", 1 => "ADV_DIRECT_IND", 2 => "ADV_NONCONN_IND", 3 => "SCAN_REQ", 4 => "SCAN_RSP", 5 => "CONNECT_IND", 6 => "ADV_SCAN_IND", _ => "ADV_EXT" };
    let addr: [u8; 6] = pdu[2..8].try_into().unwrap();
    let data: String = pdu[8..].iter().map(|b| format!("{b:02x}")).collect();
    format!("{kind} {} data={data}", addr_str(&addr))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn world() -> (Ble, Medium) {
        let mut m = Medium::new(0.0, SplitMix64::new(1));
        m.shadowing_db = 0.0;
        let mut b = Ble::default();
        b.set_clock(&Clock::new(7, 0));
        (b, m)
    }

    #[test]
    fn a_beacon_is_heard_once_per_interval_on_each_channel_with_the_media_rssi() {
        let (mut b, m) = world();
        b.command(&["B1", "beacon", "at", "5,0", "interval=100"], &m, 0).unwrap();
        b.peers[0].shadowing_db = 0.0;
        for ch in 37..=39 {
            let h = b.heard(&m, ch, 0, 1_000_000);
            assert!((9..=10).contains(&h.len()), "ten events in a second on channel {ch}: {}", h.len());
            let pl = 40.05 + 20.0 * 5f64.log10();
            assert!(h.iter().all(|x| x.rssi_dbm == (-pl).round() as i8 && x.pdu[0] & 15 == ADV_NONCONN_IND));
            for w in h.windows(2) { let d = w[1].start_us - w[0].start_us; assert!((100_000..=110_000).contains(&d), "advInterval + advDelay: {d}"); }
        }
        // the same answer for the same window, split or whole
        let whole = b.heard(&m, 38, 0, 1_000_000);
        let mut halves = b.heard(&m, 38, 0, 500_000); halves.extend(b.heard(&m, 38, 500_000, 1_000_000));
        assert_eq!(whole.iter().map(|h| h.start_us).collect::<Vec<_>>(), halves.iter().map(|h| h.start_us).collect::<Vec<_>>());
        // and after a look further on
        b.heard(&m, 38, 40_000_000, 40_100_000);
        assert_eq!(b.heard(&m, 38, 0, 1_000_000).len(), whole.len());
    }

    /// Core v5.4 Vol 6 Part B 4.4.2.2.1: advDelay is drawn for each event and the next follows from
    /// it, which keeps an advertiser from staying in step with a scanner. A 100 ms advertiser with a
    /// fixed mean of 105 ms would keep its place in ESP-IDF's scan cycles of 15 and 35 ms.
    #[test]
    fn an_advertiser_does_not_stay_in_step_with_a_scanner() {
        let (mut b, m) = world();
        b.command(&["B1", "beacon", "at", "1,0", "interval=100"], &m, 0).unwrap();
        for cycle in [15_000, 35_000] {
            let mut places = [0; 5];
            for h in b.heard(&m, 37, 0, 100_000_000) { places[(h.start_us % cycle * 5 / cycle) as usize] += 1; }
            assert!(places.iter().all(|n| (140..=240).contains(n)), "of 950 events, about 190 in each fifth of the cycle: {places:?}");
        }
    }

    #[test]
    fn far_away_beacons_fade_out_and_ibeacon_carries_its_fields() {
        let (mut b, m) = world();
        b.command(&["near", "ibeacon", "at", "3,0", "major=7", "minor=9", "tx=-4"], &m, 0).unwrap();
        b.command(&["far", "beacon", "at", "400,0"], &m, 0).unwrap();
        let h = b.heard(&m, 37, 0, 2_000_000);
        assert!(h.iter().all(|x| x.peer == 0), "400 m is out of range");
        let p = &h[0].pdu;
        assert_eq!(&p[8..11], &[2, 1, 6]);
        assert_eq!(&p[11..17], &[0x1a, 0xff, 0x4c, 0x00, 0x02, 0x15]);
        assert_eq!(&p[33..37], &[0, 7, 0, 9]);
        assert!((per(10.0, 39) - 0.308).abs() < 0.01 && per(13.0, 39) < 0.001 && per(7.0, 39) > 0.99);
    }

    #[test]
    fn wifi_interference_on_the_overlapping_channel_takes_ble_packets_away() {
        let (mut b, mut m) = world();
        b.command(&["B1", "beacon", "at", "20,0"], &m, 0).unwrap();
        b.peers[0].shadowing_db = 0.0;
        let quiet = b.heard(&m, 37, 0, 2_000_000).len();
        m.interferers.push(crate::radio::Interferer { channel: 1, power_dbm: -60.0, from_us: 0, until_us: 2_000_000 });
        assert!(b.heard(&m, 37, 0, 2_000_000).len() < quiet / 2, "WiFi channel 1 covers BLE channel 37");
        assert_eq!(b.heard(&m, 39, 0, 2_000_000).len(), quiet, "channel 39 (2480 MHz) is clear of channel 1");
    }
}
#[cfg(test)]
mod coex_tests {
    use super::*;
    #[test]
    fn the_radio_follows_the_stations_slices_unless_a_share_is_fixed() {
        let mut b = Ble::default();
        // a scan window from 0 to 50 ms; the station is associated and awake from 20 to 30 ms
        b.radio(0, 50_000, true);
        b.wifi_radio(20_000, true);
        b.wifi_radio(30_000, false);
        assert!(b.granted(5_000, 5_400) && b.granted(40_000, 40_400), "BLE's while the station dozes");
        assert!(!b.granted(25_000, 25_400), "WiFi's in its slice");
        assert!(b.radio_busy(10_000, 11_000) && !b.radio_busy(21_000, 22_000), "a PPDU is lost only outside WiFi's slice");
        b.coex_share = Some(0.5);
        assert!(b.granted(25_000, 25_400), "a fixed share ignores the station");
    }
}
#[cfg(test)]
mod late_tests {
    use super::*;
    #[test]
    fn a_peer_added_late_is_heard_in_later_windows() {
        let mut m = Medium::new(2.0, SplitMix64::new(1));
        m.shadowing_db = 0.0;
        let mut b = Ble::default();
        b.set_clock(&Clock::new(1, 0));
        b.command(&["B1", "beacon", "at", "3,0"], &m, 12_000_000).unwrap();
        let mut n = 0;
        for w in 0..30u64 { let from = 13_049_062 + w * 100_000; n += b.heard(&m, 37 + (w % 3) as u8, from, from + 50_000).len(); }
        assert!(n > 8, "{n}");
    }
}
#[cfg(test)]
mod link_tests {
    use super::*;
    use link::{ConnParams, GattServer, HostEvent, Link, Role};

    /// An extended advertiser: the central follows the ADV_EXT_IND's AuxPtr to the connectable
    /// AUX_ADV_IND and answers it with an AUX_CONNECT_REQ on its secondary channel and PHY; the
    /// link uses CSA #2 and the 2.5 ms transmitWindowDelay.
    #[test]
    fn the_central_connects_to_an_extended_advertiser_on_its_secondary_channel() {
        let mut m = Medium::new(0.0, SplitMix64::new(3));
        m.shadowing_db = 0.0;
        let mut b = Ble::default();
        b.set_clock(&Clock::new(5, 0));
        b.command(&["central", "at", "3,0"], &m, 0).unwrap();
        // ADV_EXT_IND: AdvMode 01, ADI and AuxPtr to channel 31 on LE 2M
        b.device_tx(Some(&mut m), 37, &[0x07, 7, 0x46, 0x18, 0x7b, 0x17, 31, 15, 0x20], 1_000);
        let mut aux = vec![0x07, 0, 0x49, 0x09, 1, 2, 3, 4, 5, 6, 0x7b, 0x17];
        aux.extend_from_slice(&[2, 1, 6]);
        aux[1] = aux.len() as u8 - 2;
        b.device_tx(Some(&mut m), 31, &aux, 1_500);
        assert_eq!(b.host_poll(1_500), Some(HostEvent::Advertising(vec![2, 1, 6])));
        assert!(b.adv_response(&mut m, 37, &[0x07, 7, 0x46, 0x18, 0x7b, 0x17, 31, 15, 0x20], 1_100).is_none(), "nothing to answer on a primary channel");
        b.host_connect();
        let end = 1_500 + airtime_phy_us(aux.len(), 2);
        let req = b.adv_response(&mut m, 31, &aux, end).expect("an AUX_CONNECT_REQ");
        assert_eq!((req.channel, req.start_us, req.pdu[0] & 0x2f), (31, end + 150, CONNECT_IND));
        let l = b.central_link.as_ref().unwrap();
        assert_eq!((l.params.csa2, l.params.phy, l.params.aux), (true, 2, true));
        assert_eq!(l.anchor_us(0), req.start_us + airtime_phy_us(36, 2) + 2 * link::UNIT_US);
    }

    /// The world's central connects to a device that advertises and reads its name through the
    /// medium; walked out of reach, it loses the link after the supervision timeout.
    #[test]
    fn the_central_connects_reads_and_times_out_out_of_reach() {
        let mut m = Medium::new(0.0, SplitMix64::new(3));
        m.shadowing_db = 0.0;
        let mut b = Ble::default();
        b.set_clock(&Clock::new(5, 0));
        b.command(&["central", "at", "3,0"], &m, 0).unwrap();
        let adv = pdu(ADV_IND | 0x20, false, &[1, 2, 3, 4, 5, 6], &[2, 1, 6]);
        b.device_tx(Some(&mut m), 37, &adv, 1_000);
        assert_eq!(b.host_poll(1_000), Some(HostEvent::Advertising(vec![2, 1, 6])));
        assert!(b.adv_response(&mut m, 37, &adv, 1_100).is_none(), "nobody asked to connect");
        b.host_connect();
        let connect = b.adv_response(&mut m, 37, &adv, 2_000).expect("a CONNECT_IND");
        assert_eq!(connect.start_us, 2_150);
        let (init, adv_a, params) = ConnParams::parse(&connect.pdu).unwrap();
        assert_eq!((init, adv_a, params.csa2, params.interval), (CENTRAL_ADDRESS, [1, 2, 3, 4, 5, 6], true, 24));
        assert!(link::valid_access_address(params.access_address));
        assert_eq!(b.host_poll(2_200), Some(HostEvent::Connected));
        // the device's side: a peripheral link with a GATT server
        let mut dev = Link::new(Role::Peripheral, params, connect.start_us + airtime_us(36));
        dev.events.clear();
        let server = GattServer::new("dev", None);
        b.host_send(4, &[0x0a, 3, 0]);
        let mut t = 2_500;
        let mut name = None;
        for _ in 0..400 {
            let ch = dev.channel;
            if let Some(h) = b.conn_rx(&mut m, ch, t, t + 40_000) {
                dev.peripheral_rx(ch, &h.pdu, h.start_us);
                let end = h.start_us + airtime_us(h.pdu.len());
                let (s, answer) = dev.peripheral_tx(ch, end, end + 1_000).unwrap();
                b.conn_tx(&mut m, ch, &answer, s);
                t = s + airtime_us(answer.len());
            } else { t += 40_000; dev.peripheral_advance(t); }
            while let Some(e) = dev.events.pop_front() {
                if let HostEvent::L2cap(4, r) = e { dev.send_l2cap(4, &server.request(&r).unwrap()); }
            }
            while let Some(e) = b.host_poll(t) { if let HostEvent::L2cap(4, a) = e { name = Some(a); } }
            if name.is_some() { break }
        }
        assert_eq!(name.as_deref(), Some(&b"\x0bdev"[..]));
        // 400 m away nothing gets through: the link ends 5 s after the last PDU (reason 0x08)
        b.command(&["central", "at", "400,0"], &m, t).unwrap();
        let mut ended = None;
        for k in 1..300u64 {
            let now = t + k * 30_000;
            let _ = b.conn_rx(&mut m, dev.channel, now, now + 1_000);
            while let Some(e) = b.host_poll(now) { if let HostEvent::Disconnected(r) = e { ended = Some((r, now - t)); } }
            if ended.is_some() { break }
        }
        let (reason, after) = ended.expect("the link ends");
        assert_eq!(reason, 0x08);
        assert!((5_000_000..5_100_000).contains(&after), "{after}");
        assert!(b.central_link.is_none());
    }
}
