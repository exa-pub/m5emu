//! BLE on the world's radio medium (docs/world.md, "BLE", step 11): peers that advertise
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
//! `advDelay` apart, the delay drawn from 0-10 ms (its mean accumulates, each draw jitters around
//! it: `Peer::event_us`); in each event it sends the PDU on 37, 38 and
//! 39 in turn. The gap between the channels (the PDU's airtime + 150 µs) is a **guess**: real
//! controllers take 0.3-1 ms. Whether a PDU arrives is a draw from (seed, peer, event, channel),
//! so asking twice or in other windows gives the same answer.
//!
//! Errors: the ESP32-S3 datasheet gives -97 dBm sensitivity for 1 Mbit/s (30.8 % PER for 37-byte
//! payloads, the spec's test condition); over the thermal noise of a 1 MHz receiver with a 7 dB
//! noise figure (-107 dBm) that is 10 dB SNR. Around it the BER falls two decades per dB, as for
//! WiFi (**guess**). Transmit powers are a peer's `tx=` (default 0 dBm, **guess** for a beacon).

use crate::clock::{Clock, SplitMix64};
use crate::radio::{Medium, Pos, Track};

/// The access address of every advertising channel PDU.
pub const ADV_ACCESS_ADDRESS: u32 = 0x8E89_BED6;
/// Advertising PDU types (Core v5.4 Vol 6 Part B 2.3).
pub const ADV_IND: u8 = 0;
pub const ADV_NONCONN_IND: u8 = 2;
pub const SCAN_REQ: u8 = 3;
pub const SCAN_RSP: u8 = 4;
pub const CONNECT_IND: u8 = 5;
pub const ADV_SCAN_IND: u8 = 6;

/// The SNR at which a 37-byte advertising payload is lost 30.8 % of the time.
const SNR_THRESHOLD_DB: f64 = 10.0;
/// The interframe space.
pub const T_IFS_US: u64 = 150;

/// The centre frequency of a BLE channel index (0-36 data, 37-39 advertising), in MHz.
pub fn channel_mhz(ch: u8) -> f64 {
    match ch { 37 => 2402.0, 38 => 2426.0, 39 => 2480.0, 0..=10 => 2404.0 + 2.0 * ch as f64, _ => 2428.0 + 2.0 * (ch as f64 - 11.0) }
}

/// Airtime of a PDU of `len` bytes (header included) on the 1M PHY: preamble 1, access address
/// 4, the PDU, CRC 3 bytes at 1 µs a bit.
pub fn airtime_us(len: usize) -> u64 { 8 * (1 + 4 + len as u64 + 3) }

/// The probability that a PDU of `len` bytes (header included) is lost at `snr_db`.
pub fn per(snr_db: f64, len: usize) -> f64 {
    let bits = 8.0 * (1 + 4 + len + 3) as f64;
    let ref_bits = 8.0 * (1 + 4 + 2 + 37 + 3) as f64;
    let at_threshold = -(1.0f64 - 0.308).ln() / ref_bits;
    let ber = (at_threshold * 10f64.powf(2.0 * (SNR_THRESHOLD_DB - snr_db))).min(0.5);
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
    /// the first advertising event
    start_us: u64,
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
    /// When advertising event `k` begins. Each event follows the last by `advInterval` +
    /// `advDelay`, so the delays add up and an advertiser drifts against a scanner's windows. A
    /// draw for every event would make the start of event k a sum of k draws; instead the mean
    /// delay (5 ms) accumulates and each event's own draw is its jitter around that (an
    /// approximation: gaps of 95-115 ms for a 100 ms interval where the spec has 100-110).
    fn event_us(&self, k: u64, seed: u64) -> u64 {
        let delay = SplitMix64::new(seed ^ self.id.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ k.wrapping_mul(0xd1b5_4a32_d192_ed03)).below(10_001);
        (self.start_us + k * (self.interval_us + 5_000) + delay).saturating_sub(5_000).max(self.start_us)
    }
}

fn pdu(kind: u8, random: bool, addr: &[u8; 6], data: &[u8]) -> Vec<u8> {
    let mut p = vec![kind | if random { 0x40 } else { 0 }, (6 + data.len()) as u8];
    p.extend_from_slice(addr);
    p.extend_from_slice(data);
    p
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
    pub fn heard(&self, medium: &Medium, channel: u8, from_us: u64, to_us: u64) -> Vec<Heard> {
        let mut out = Vec::new();
        if !(37..=39).contains(&channel) || to_us <= from_us { return out; }
        for (i, p) in self.peers.iter().enumerate().filter(|(_, p)| p.enabled && p.interval_us > 0) {
            let offset = (channel - 37) as u64 * p.hop_us();
            let first = from_us.saturating_sub(p.start_us + 5_001 + offset) / (p.interval_us + 5_000);
            let mut k = first;
            loop {
                let t = p.event_us(k, self.seed) + offset;
                if t >= to_us { break; }
                let pdu = p.adv_pdu();
                if t >= from_us && t + airtime_us(pdu.len()) <= to_us && t >= p.start_us {
                    let rssi = Self::rssi_dbm(medium, &p.at, p.tx_dbm, p.shadowing_db, t);
                    let snr = rssi - medium.noise_narrow_dbm(channel_mhz(channel), 1.0, t);
                    let draw = SplitMix64::new(self.seed ^ 0x5eed ^ p.id.rotate_left(29) ^ k.wrapping_mul(0x2545_f491_4f6c_dd1d) ^ channel as u64).next_u64();
                    if (draw >> 11) as f64 / (1u64 << 53) as f64 >= per(snr, pdu.len()) {
                        out.push(Heard { pdu, channel, start_us: t, rssi_dbm: rssi.round().clamp(-127.0, 20.0) as i8, peer: i });
                    }
                }
                k += 1;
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
    pub fn device_tx(&mut self, channel: u8, pdu: &[u8], now_us: u64) {
        self.device_pdus += 1;
        if self.log && self.device_adv.as_ref().is_none_or(|(p, _)| p != pdu) {
            eprintln!("[ble-world] {} us: the device advertises on {channel}: {}", now_us, describe(pdu));
        }
        self.device_adv = Some((pdu.to_vec(), now_us));
    }

    /// A `ble ...` scenario command (the words after `ble`):
    ///
    /// - `NAME beacon|ibeacon|sensor|phone [at X,Y] [tx=DBM] [interval=MS] [name=S] [uuid=HEX]
    ///   [major=N] [minor=N] [data=HEX] [rsp=HEX] [addr=HEX] [shadowing=DB]`: a new peer,
    ///   advertising from now (the link's shadowing is drawn from the seed unless given);
    /// - `NAME at X,Y`, `NAME off`, `NAME on`;
    /// - `central at X,Y`: where the phone that connects to the device stands.
    pub fn command(&mut self, w: &[&str], medium: &Medium, now_us: u64) -> Result<String, String> {
        let point = |s: &str| -> Result<Pos, String> {
            let (x, y) = s.split_once(',').ok_or_else(|| format!("{s}: expected X,Y in metres"))?;
            Ok(Pos::new(x.parse().map_err(|_| format!("{x}: not a number"))?, y.parse().map_err(|_| format!("{y}: not a number"))?))
        };
        let device = medium.device.pos(now_us);
        match w {
            ["central", "at", p] => { let pos = point(p)?; self.central = Some(Track::at(pos)); Ok(format!("the central at {},{}", pos.x, pos.y)) }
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
                                       pdu_type, adv_data, scan_rsp, enabled: true, shadowing_db, start_us: now_us, id });
                let p = self.peers.last().unwrap();
                Ok(format!("{name}: {:?} {} at {},{}, {} dBm every {} ms, {:.0} dBm at the device", kind, addr_str(&p.addr), pos.x, pos.y, tx, interval_ms,
                           Self::rssi_dbm(medium, &p.at, tx, shadowing_db, now_us)))
            }
            _ => Err("ble NAME beacon|ibeacon|sensor|phone [at X,Y] [tx=DBM] [interval=MS] ..., ble NAME at X,Y|off|on, ble central at X,Y".into()),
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
            for w in h.windows(2) { let d = w[1].start_us - w[0].start_us; assert!((95_000..=115_000).contains(&d), "advDelay keeps events 95-115 ms apart: {d}"); }
        }
        // the same answer for the same window, split or whole
        let whole = b.heard(&m, 38, 0, 1_000_000);
        let mut halves = b.heard(&m, 38, 0, 500_000); halves.extend(b.heard(&m, 38, 500_000, 1_000_000));
        assert_eq!(whole.len(), halves.len());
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
