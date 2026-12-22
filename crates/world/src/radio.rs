//! The radio medium (docs/world/radio.md): where the access point and the device are,
//! the walls between them, the path loss, the noise and interference on the channel, and what
//! that does to each frame.
//!
//! - **Geometry.** Positions in metres (x, y) and a floor. Movement is piecewise linear in
//!   emulated time (`move ... speed`), evaluated when a frame is sent: nothing is stepped.
//! - **Path loss.** The default is the IEEE 802.11ax (TGax) residential model, a dual-slope
//!   log-distance model: 40.05 + 20 log10(f / 2.4 GHz) + 20 log10(min(d, 5)) + 35 log10(d / 5)
//!   beyond 5 m, + 18.3 F^((F + 2)/(F + 1) - 0.46) for F floors, + the walls crossed
//!   (IEEE 802.11-14/0980r16). The alternative is a single-slope log-distance model with
//!   exponent n (ITU-R P.1238): 40.05 + 10 n log10(d). Shadowing is log-normal, σ 5 dB, drawn once
//!   per link from the seed (TGax draws it per link).
//! - **Walls** are segments with a loss: drywall 3, brick 8, concrete 15 dB, or 5 dB (TGax's
//!   flat wall); the materials are **guesses** in the range of NISTIR 6055.
//! - **Noise**: -174 dBm/Hz + 10 log10(20 MHz) + a 7 dB noise figure (**guess**) = -94 dBm, plus
//!   the interferers on overlapping channels, weakened by how far their channel is (one to four
//!   channels away a **guess** from the overlap of 20 MHz channels 5 MHz apart and the OFDM
//!   spectral mask; from five on 37 dB, from the datasheet's adjacent channel rejection).
//! - **Contention**: another BSS on the channel holds the medium busy at or above -82 dBm, the
//!   level a preamble must be heard at; anything else in the channel, whose preamble the receiver
//!   does not decode, at -62 dBm, 20 dB above (IEEE 802.11-2020 17.3.10.6).
//! - **Errors.** Each rate has the receive sensitivity Espressif measured: the ESP32-S3's (datasheet
//!   v2.2, table 6-4), for HE the ESP32-C6's (datasheet v1.6, table 6-4), taken for both ends. It
//!   is the level where 8 % of 1024-byte (802.11b), 10 % of 1000-byte (802.11a/g) or 10 % of
//!   4096-byte (HT, HE) frames are lost (the PER limits: ibid. 6.1.2; the lengths: IEEE
//!   802.11-2020 15.4.8.2, 16.3.8.2, 17.3.10.2, 19.3.19.2), so 7-18 dB better than the standard's
//!   minimum. Over the -94 dBm noise that is the rate's threshold SNR, negative for DSSS, whose
//!   spreading gains 10 dB. A frame is lost by its bits: PER(L) = 1 - (1 - BER)^(8L), the BER
//!   set to give that loss and changing two decades per dB around it (**guess** for coded waterfalls).
//! - **RSSI** = transmit power (20 dBm at both ends: the ESP32-S3 sends at 18.5 to 21 dBm by rate,
//!   ibid. table 6-2; an access point's is a **guess**) - path loss, rounded to dBm.
//!
//! Datasheets: [ESP32-S3](https://www.espressif.com/sites/default/files/documentation/esp32-s3_datasheet_en.pdf),
//! [ESP32-C6](https://www.espressif.com/sites/default/files/documentation/esp32-c6_datasheet_en.pdf).

use crate::air::Phy;
use crate::clock::SplitMix64;

/// A place: metres east and north, and a floor.
#[derive(Clone, Copy, Debug, PartialEq, emu_snap::Snap)]
pub struct Pos { pub x: f64, pub y: f64, pub floor: i32 }

impl Pos {
    pub fn new(x: f64, y: f64) -> Self { Pos { x, y, floor: 0 } }
    fn dist(&self, o: &Pos) -> f64 { ((self.x - o.x).powi(2) + (self.y - o.y).powi(2)).sqrt() }
}

/// Where something is over time: from `from` at `t0_us`, moving to `to` at `speed` m/s.
#[derive(Clone, Copy, Debug, PartialEq, emu_snap::Snap)]
pub struct Track { from: Pos, to: Pos, t0_us: u64, speed: f64 }

impl Track {
    pub fn at(p: Pos) -> Self { Track { from: p, to: p, t0_us: 0, speed: 0.0 } }
    pub const fn at_origin() -> Self { let p = Pos { x: 0.0, y: 0.0, floor: 0 }; Track { from: p, to: p, t0_us: 0, speed: 0.0 } }
    pub fn pos(&self, now_us: u64) -> Pos {
        let d = self.from.dist(&self.to);
        if d == 0.0 || self.speed <= 0.0 { return self.to; }
        let gone = (now_us.saturating_sub(self.t0_us) as f64 / 1e6 * self.speed).min(d);
        let f = gone / d;
        Pos { x: self.from.x + (self.to.x - self.from.x) * f, y: self.from.y + (self.to.y - self.from.y) * f, floor: self.to.floor }
    }
    /// Move from wherever it is at `now_us` to `to` at `speed` m/s (0: at once).
    pub fn move_to(&mut self, to: Pos, speed: f64, now_us: u64) {
        let from = self.pos(now_us);
        *self = Track { from, to, t0_us: now_us, speed };
    }
}

#[derive(Clone, Copy, Debug, PartialEq, emu_snap::Snap)]
pub struct Wall { pub a: Pos, pub b: Pos, pub loss_db: f64 }

/// The loss of a wall material (**guesses**, NISTIR 6055's range), or a number of dB.
pub fn wall_loss(material: &str) -> Option<f64> {
    match material { "drywall" => Some(3.0), "brick" => Some(8.0), "concrete" => Some(15.0), "wall" | "" => Some(5.0), m => m.trim_end_matches("dB").parse().ok() }
}

#[derive(Clone, Copy, Debug, PartialEq, emu_snap::Snap)]
pub enum PathLoss { Tgax, LogDistance { exponent: f64 } }

/// Something else on the air: a channel, its power at the device, and when.
#[derive(Clone, Copy, Debug, PartialEq, emu_snap::Snap)]
pub struct Interferer { pub channel: u8, pub power_dbm: f64, pub from_us: u64, pub until_us: u64 }

/// The noise of a 20 MHz receiver with a 7 dB noise figure.
pub const THERMAL_NOISE_DBM: f64 = -174.0 + 73.0103 + 7.0;
/// Transmit power of the access point and the station (see the module's description).
pub const TX_POWER_DBM: f64 = 20.0;
/// Clear channel assessment (IEEE 802.11-2020 17.3.10.6): the medium is busy from this level of an
/// 802.11 signal on the channel, and from `CCA_ED_DBM` of any other.
pub const CCA_DBM: f64 = -82.0;
pub const CCA_ED_DBM: f64 = CCA_DBM + 20.0;

#[derive(emu_snap::Snap)]
pub struct Medium {
    pub device: Track,
    pub walls: Vec<Wall>,
    pub model: PathLoss,
    pub interferers: Vec<Interferer>,
    /// processes that hold the channel part of the time: other BSSs, microwave ovens
    pub sources: Vec<Source>,
    pub shadowing_db: f64,
    rng: SplitMix64,
}

/// Something else on the air that comes and goes (docs/world/radio.md, "Interference and
/// contention"): it is sampled when a frame is sent, never stepped.
#[derive(Debug, emu_snap::Snap)]
pub struct Source {
    pub name: String,
    pub kind: SourceKind,
    pub enabled: bool,
    /// when it was switched on: a microwave's mains phase counts from here
    pub from_us: u64,
    /// a busy-time process's on-periods, drawn ahead as they are asked for
    timeline: std::cell::RefCell<Timeline>,
}

#[derive(Clone, Copy, Debug, PartialEq, emu_snap::Snap)]
pub enum SourceKind {
    /// another BSS on `channel`, heard at the device at `power_dbm`, busy `duty` of the time in
    /// bursts of `burst_us` on average: on and off periods are exponential (a renewal process,
    /// **guess** for the shape of foreign traffic)
    Bss { channel: u8, power_dbm: f64, duty: f64, burst_us: u64 },
    /// a microwave oven at `at` leaking `eirp_dbm` over 2440-2475 MHz, on for one half of every
    /// mains cycle (the magnetron conducts on one half-wave; the band, the 0 dBm default and the
    /// flat spectrum are **guesses** in the range of published measurements, -40 to -60 dBm a few
    /// metres away)
    Microwave { at: Track, eirp_dbm: f64, mains_hz: f64 },
}

#[derive(Debug, emu_snap::Snap)]
struct Timeline { rng: SplitMix64, spans: std::collections::VecDeque<(u64, u64)>, horizon: u64 }

/// The band a microwave oven's leakage covers, MHz.
const MICROWAVE_MHZ: (f64, f64) = (2440.0, 2475.0);

impl Source {
    pub fn new(name: &str, kind: SourceKind, now_us: u64, rng: SplitMix64) -> Self {
        Source { name: name.to_string(), kind, enabled: true, from_us: now_us, timeline: std::cell::RefCell::new(Timeline { rng, spans: Default::default(), horizon: now_us }) }
    }
    /// The on-period around `t`, if it is on then.
    pub fn on_at(&self, t: u64) -> Option<(u64, u64)> {
        if !self.enabled || t < self.from_us { return None; }
        match self.kind {
            SourceKind::Microwave { mains_hz, .. } => {
                let period = (1e6 / mains_hz.max(1.0)) as u64;
                let phase = (t - self.from_us) % period;
                (phase < period / 2).then(|| (t - phase, t - phase + period / 2))
            }
            SourceKind::Bss { duty, burst_us, .. } => {
                if duty <= 0.0 { return None; }
                if duty >= 1.0 { return Some((t, u64::MAX)); }
                let mut tl = self.timeline.borrow_mut();
                let off_mean = burst_us as f64 * (1.0 - duty) / duty;
                while tl.horizon <= t {
                    let u1 = ((tl.rng.next_u64() >> 11) as f64 / (1u64 << 53) as f64).max(1e-12);
                    let u2 = ((tl.rng.next_u64() >> 11) as f64 / (1u64 << 53) as f64).max(1e-12);
                    let start = tl.horizon + (-off_mean * u1.ln()) as u64;
                    let end = start + ((-(burst_us as f64) * u2.ln()) as u64).max(1);
                    tl.spans.push_back((start, end));
                    tl.horizon = end;
                }
                // what lies far behind is not asked for again (frames are sent in time order)
                while tl.spans.len() > 4096 { tl.spans.pop_front(); }
                let i = tl.spans.partition_point(|&(_, e)| e <= t);
                tl.spans.get(i).copied().filter(|&(s, _)| s <= t)
            }
        }
    }
    /// Whether it is on at any time in [from, to).
    fn on_during(&self, from: u64, to: u64) -> bool {
        match self.kind {
            SourceKind::Microwave { mains_hz, .. } => {
                if to.saturating_sub(from) >= (1e6 / mains_hz.max(1.0)) as u64 / 2 { return self.enabled && to > self.from_us; }
                self.on_at(from).is_some() || self.on_at(to.saturating_sub(1)).is_some()
            }
            SourceKind::Bss { .. } => {
                if self.on_at(from).is_some() { return true; }
                // a burst that starts inside the window
                self.on_at(to.saturating_sub(1)); // draws far enough
                let tl = self.timeline.borrow();
                tl.spans.iter().any(|&(s, e)| s < to && e > from)
            }
        }
    }
}

/// Segments ab and cd cross (on the same floor).
fn crosses(a: &Pos, b: &Pos, c: &Pos, d: &Pos) -> bool {
    let o = |p: &Pos, q: &Pos, r: &Pos| (q.x - p.x) * (r.y - p.y) - (q.y - p.y) * (r.x - p.x);
    let (d1, d2, d3, d4) = (o(c, d, a), o(c, d, b), o(a, b, c), o(a, b, d));
    (d1 > 0.0) != (d2 > 0.0) && (d3 > 0.0) != (d4 > 0.0)
}

/// The centre frequency of a WiFi channel, MHz: 2407 + 5n in 2.4 GHz (2484 for 14), 5000 + 5n in
/// 5 GHz (IEEE 802.11-2020 annex E, operating classes 81, 82, 115-130).
pub fn channel_mhz(channel: u8) -> f64 {
    match channel { 14 => 2484.0, 1..=13 => 2407.0 + 5.0 * channel as f64, _ => 5000.0 + 5.0 * channel as f64 }
}

/// What a 5 GHz channel loses more than 2.4 GHz in the TGax model: 20 log10(f / 2.4 GHz).
pub fn band_loss_db(channel: u8) -> f64 { if channel > 14 { 20.0 * (channel_mhz(channel) / 2400.0).log10() } else { 0.0 } }

/// The receive sensitivity of a rate, dBm, and what it means: the share of frames lost there and
/// their length (see the module's description). HE MCS 10 and 11, which no ESP32 receives, follow
/// the standard's steps from MCS 9 (IEEE 802.11ax-2021 table 27-51).
pub fn sensitivity(phy: Phy) -> (f64, f64, usize) {
    match phy {
        Phy::Dsss { rate_100kbps, .. } => (match rate_100kbps { 10 => -98.4, 20 => -95.4, 55 => -93.0, _ => -88.6 }, 0.08, 1024),
        Phy::Ofdm { mbps } => (match mbps { 6 => -93.2, 9 => -91.8, 12 => -91.2, 18 => -88.6, 24 => -86.0, 36 => -82.4, 48 => -78.2, _ => -76.5 }, 0.1, 1000),
        Phy::Ht { mcs, bw40, .. } => {
            const HT20: [f64; 8] = [-92.6, -91.0, -88.2, -85.0, -81.8, -77.4, -75.8, -74.2];
            const HT40: [f64; 8] = [-90.0, -88.0, -85.2, -82.0, -79.0, -74.4, -72.8, -71.4];
            ((if bw40 { HT40 } else { HT20 })[(mcs & 7) as usize], 0.1, 4096)
        }
        Phy::He { mcs, .. } => ([-93.8, -91.2, -88.4, -85.6, -82.2, -78.4, -76.6, -74.8, -71.0, -69.0, -66.0, -64.0][(mcs as usize).min(11)], 0.1, 4096),
    }
}
/// The SNR (dB) of a rate's sensitivity over the noise of the medium's receiver.
pub fn threshold_snr_db(phy: Phy) -> f64 { sensitivity(phy).0 - THERMAL_NOISE_DBM }

/// The bit error rate after decoding at `snr_db`: the one that loses the sensitivity's share of its
/// frames at the rate's threshold, falling two decades per dB above it and rising as much below, up
/// to 1/2 (the slope is a **guess** for coded waterfalls).
pub fn ber(phy: Phy, snr_db: f64) -> f64 {
    let (_, per, bytes) = sensitivity(phy);
    let at_threshold = -(1.0 - per).ln() / (bytes as f64 * 8.0);
    (at_threshold * 10f64.powf(2.0 * (threshold_snr_db(phy) - snr_db))).min(0.5)
}

/// The probability that a `bytes`-long MPDU is lost at `snr_db`: 1 - (1 - BER)^bits.
pub fn per(phy: Phy, snr_db: f64, bytes: usize) -> f64 {
    1.0 - (1.0 - ber(phy, snr_db)).powf(8.0 * bytes as f64)
}

impl Medium {
    /// The access point at the origin and the device `distance` m east, nothing in between.
    pub fn new(distance: f64, rng: SplitMix64) -> Self {
        let mut rng = rng;
        // log-normal shadowing, σ 5 dB: Box-Muller from two uniform draws
        let (u1, u2) = ((rng.next_u64() >> 11) as f64 / (1u64 << 53) as f64, (rng.next_u64() >> 11) as f64 / (1u64 << 53) as f64);
        let shadowing_db = 5.0 * (-2.0 * u1.max(1e-12).ln()).sqrt() * (2.0 * std::f64::consts::PI * u2).cos();
        Medium { device: Track::at(Pos::new(distance, 0.0)), walls: Vec::new(), model: PathLoss::Tgax,
                 interferers: Vec::new(), sources: Vec::new(), shadowing_db, rng }
    }
    /// The path loss between an access point at `ap` and the device.
    pub fn path_loss_db(&self, ap: &Track, now_us: u64) -> f64 {
        let (a, b) = (ap.pos(now_us), self.device.pos(now_us));
        let d = a.dist(&b).max(0.1);
        let floors = (a.floor - b.floor).unsigned_abs() as f64;
        let base = match self.model {
            PathLoss::Tgax => 40.05 + 20.0 * d.min(5.0).log10() + if d > 5.0 { 35.0 * (d / 5.0).log10() } else { 0.0 }
                + if floors > 0.0 { 18.3 * floors.powf((floors + 2.0) / (floors + 1.0) - 0.46) } else { 0.0 },
            PathLoss::LogDistance { exponent } => 40.05 + 10.0 * exponent * d.log10(),
        };
        let walls: f64 = self.walls.iter().filter(|w| crosses(&a, &b, &w.a, &w.b)).map(|w| w.loss_db).sum();
        base + walls + self.shadowing_db
    }
    pub fn rssi_dbm(&self, ap: &Track, now_us: u64) -> f64 { TX_POWER_DBM - self.path_loss_db(ap, now_us) }
    /// The RSSI of an access point on `channel`: in 5 GHz the TGax model's 20 log10(f / 2.4 GHz)
    /// more path loss (7 dB on channel 36); 2.4 GHz channels are taken at 2.4 GHz.
    pub fn rssi_on_dbm(&self, ap: &Track, channel: u8, now_us: u64) -> f64 { self.rssi_dbm(ap, now_us) - band_loss_db(channel) }
    /// The path loss between `a` and the device without the access point link's shadowing draw:
    /// other links (BLE peers) draw their own.
    pub fn path_loss_unshadowed_db(&self, a: &Track, now_us: u64) -> f64 { self.path_loss_db(a, now_us) - self.shadowing_db }
    /// Noise and interference in a `bw_mhz` wide receiver centred on `mhz` (a BLE channel): thermal
    /// noise with the same 7 dB noise figure, plus the share of each active 20 MHz interferer
    /// that falls into the band (its power spread evenly over 20 MHz, none beyond ±10 MHz:
    /// **guess**, a flat spectrum without skirts).
    pub fn noise_narrow_dbm(&self, mhz: f64, bw_mhz: f64, now_us: u64) -> f64 {
        let mut mw = 10f64.powf((-174.0 + 10.0 * (bw_mhz * 1e6).log10() + 7.0) / 10.0);
        for i in self.interferers.iter().filter(|i| (i.from_us..i.until_us).contains(&now_us)) {
            let centre = 2407.0 + 5.0 * i.channel as f64;
            let overlap = ((centre + 10.0).min(mhz + bw_mhz / 2.0) - (centre - 10.0).max(mhz - bw_mhz / 2.0)).max(0.0);
            if overlap > 0.0 { mw += 10f64.powf(i.power_dbm / 10.0) * overlap / 20.0; }
        }
        for s in self.sources.iter().filter(|s| s.on_at(now_us).is_some()) {
            let p = match s.kind {
                SourceKind::Bss { channel, power_dbm, .. } => {
                    let centre = 2407.0 + 5.0 * channel as f64;
                    let overlap = ((centre + 10.0).min(mhz + bw_mhz / 2.0) - (centre - 10.0).max(mhz - bw_mhz / 2.0)).max(0.0);
                    if overlap > 0.0 { power_dbm + 10.0 * (overlap / 20.0).log10() } else { -200.0 }
                }
                SourceKind::Microwave { at, eirp_dbm, .. } => self.microwave_share_dbm(at, eirp_dbm, mhz - bw_mhz / 2.0, mhz + bw_mhz / 2.0, now_us),
            };
            mw += 10f64.powf(p / 10.0);
        }
        10.0 * mw.log10()
    }
    /// A uniform draw in [0, 1) from the medium's stream.
    pub fn uniform(&mut self) -> f64 { (self.rng.next_u64() >> 11) as f64 / (1u64 << 53) as f64 }
    /// Noise plus the interference on `channel` at `now_us`, in dBm.
    pub fn noise_dbm(&self, channel: u8, now_us: u64) -> f64 { self.noise_during_dbm(channel, now_us, now_us + 1) }
    /// Noise plus every interferer on `channel` that is on at some time in [from_us, to_us): a
    /// frame in the air then meets it.
    pub fn noise_during_dbm(&self, channel: u8, from_us: u64, to_us: u64) -> f64 {
        let mut mw = 10f64.powf(THERMAL_NOISE_DBM / 10.0);
        for i in self.interferers.iter().filter(|i| i.from_us < to_us && from_us < i.until_us) {
            mw += 10f64.powf((i.power_dbm - Self::rejection_db(channel, i.channel)) / 10.0);
        }
        for s in self.sources.iter().filter(|s| s.on_during(from_us, to_us)) {
            mw += 10f64.powf(self.source_power_dbm(s, channel, from_us) / 10.0);
        }
        10.0 * mw.log10()
    }
    /// What a source puts into a 20 MHz receiver on `channel`, dBm.
    pub fn source_power_dbm(&self, s: &Source, channel: u8, now_us: u64) -> f64 {
        match s.kind {
            SourceKind::Bss { channel: c, power_dbm, .. } => power_dbm - Self::rejection_db(channel, c),
            SourceKind::Microwave { at, eirp_dbm, .. } => {
                let centre = 2407.0 + 5.0 * channel as f64;
                self.microwave_share_dbm(at, eirp_dbm, centre - 10.0, centre + 10.0, now_us)
            }
        }
    }
    /// A microwave's power in [lo, hi] MHz at the device: its leakage spread evenly over its band.
    fn microwave_share_dbm(&self, at: Track, eirp_dbm: f64, lo: f64, hi: f64, now_us: u64) -> f64 {
        let overlap = (hi.min(MICROWAVE_MHZ.1) - lo.max(MICROWAVE_MHZ.0)).max(0.0);
        if overlap == 0.0 { return -200.0; }
        eirp_dbm - self.path_loss_unshadowed_db(&at, now_us) + 10.0 * (overlap / (MICROWAVE_MHZ.1 - MICROWAVE_MHZ.0)).log10()
    }
    /// How much of an interferer `other` reaches a receiver on `channel`: 20 MHz channels 5 MHz
    /// apart overlap by 75, 50 and 25 % one to three channels away, and four away the spectral
    /// mask's -20 dBr skirt remains (**guess**). Five away (25 MHz) the ESP32-S3 stands 16 dB
    /// (MCS 7) to 31 dB (6 Mbit/s) more than a signal 3 dB above its sensitivity (datasheet table
    /// 6-6): the interferer is then as strong as the noise, 39 and 35 dB down.
    fn rejection_db(channel: u8, other: u8) -> f64 {
        match channel.abs_diff(other) { 0 => 0.0, 1 => 1.2, 2 => 3.0, 3 => 6.0, 4 => 20.0, _ => 37.0 }
    }
    /// Until when an interferer strong enough to trip CCA keeps the medium busy, if one does now.
    pub fn busy_until(&self, channel: u8, now_us: u64) -> Option<u64> {
        let bursts = self.interferers.iter()
            .filter(|i| (i.from_us..i.until_us).contains(&now_us) && i.power_dbm - Self::rejection_db(channel, i.channel) >= CCA_ED_DBM)
            .map(|i| i.until_us);
        // only a BSS on the same channel is heard by its preambles
        let threshold = |s: &Source| match s.kind { SourceKind::Bss { channel: c, .. } if c == channel => CCA_DBM, _ => CCA_ED_DBM };
        let sources = self.sources.iter()
            .filter_map(|s| s.on_at(now_us).filter(|_| self.source_power_dbm(s, channel, now_us) >= threshold(s))).map(|(_, end)| end);
        bursts.chain(sources).max()
    }
    pub fn snr_db(&self, ap: &Track, channel: u8, now_us: u64) -> f64 { self.rssi_on_dbm(ap, channel, now_us) - self.noise_dbm(channel, now_us) }
    /// Whether one MPDU of `bytes` at `phy` arrives: a draw from the seeded stream against its PER.
    pub fn arrives(&mut self, ap: &Track, phy: Phy, channel: u8, bytes: usize, now_us: u64) -> bool {
        // the frame ends at `now_us`; whatever was on while it was in the air counts
        let start = now_us.saturating_sub(crate::wifi::phy::airtime_us(phy, bytes));
        let snr = self.rssi_on_dbm(ap, channel, now_us) - self.noise_during_dbm(channel, start, now_us.max(start + 1));
        let p = per(phy, snr, bytes);
        (self.rng.next_u64() >> 11) as f64 / (1u64 << 53) as f64 >= p
    }

}

#[cfg(test)]
mod tests {
    use super::*;

    fn medium(d: f64) -> Medium { let mut m = Medium::new(d, SplitMix64::new(1)); m.shadowing_db = 0.0; m }
    const AP: Track = Track::at_origin();

    #[test]
    fn tgax_path_loss_is_dual_slope_and_walls_add() {
        let mut m = medium(5.0);
        assert!((m.path_loss_db(&AP, 0) - (40.05 + 20.0 * 5f64.log10())).abs() < 1e-9);
        m.device = Track::at(Pos::new(50.0, 0.0));
        assert!((m.path_loss_db(&AP, 0) - (40.05 + 20.0 * 5f64.log10() + 35.0)).abs() < 1e-9, "35 dB a decade beyond 5 m");
        let before = m.path_loss_db(&AP, 0);
        m.walls.push(Wall { a: Pos::new(10.0, -5.0), b: Pos::new(10.0, 5.0), loss_db: 15.0 });
        m.walls.push(Wall { a: Pos::new(60.0, -5.0), b: Pos::new(60.0, 5.0), loss_db: 15.0 });
        assert!((m.path_loss_db(&AP, 0) - before - 15.0).abs() < 1e-9, "only the wall in between counts");
    }

    #[test]
    fn a_moving_device_is_where_its_speed_takes_it() {
        let mut m = medium(2.0);
        m.device.move_to(Pos::new(32.0, 0.0), 1.0, 5_000_000);
        assert_eq!(m.device.pos(5_000_000).x, 2.0);
        assert!((m.device.pos(15_000_000).x - 12.0).abs() < 1e-9);
        assert_eq!(m.device.pos(60_000_000).x, 32.0);
    }

    #[test]
    fn each_rate_loses_what_the_datasheet_says_at_its_sensitivity() {
        let mcs7 = Phy::Ht { mcs: 7, sgi: false, bw40: false };
        let dsss = Phy::Dsss { rate_100kbps: 10, short_preamble: false };
        for (phy, level, bytes, lost) in [(mcs7, -74.2, 4096, 0.1), (Phy::Ofdm { mbps: 6 }, -93.2, 1000, 0.1), (dsss, -98.4, 1024, 0.08)] {
            assert!((per(phy, level - THERMAL_NOISE_DBM, bytes) - lost).abs() < 1e-6, "{phy:?}");
        }
        assert!(per(mcs7, threshold_snr_db(mcs7) + 1.0, 4096) < 0.002);
        assert!(per(mcs7, threshold_snr_db(mcs7) - 1.0, 4096) > 0.99);
        assert!(per(mcs7, threshold_snr_db(mcs7) - 3.0, 100) > 0.99, "short frames too, well below the threshold");
        assert!(per(mcs7, 19.0, 100) < per(mcs7, 19.0, 1500));
        // every faster rate of a kind needs more
        for rates in [vec![6u8, 9, 12, 18, 24, 36, 48, 54].into_iter().map(|mbps| Phy::Ofdm { mbps }).collect::<Vec<_>>(),
                      (0..8).map(|mcs| Phy::Ht { mcs, sgi: false, bw40: false }).collect(), (0..12).map(|mcs| Phy::He { mcs, gi_ns: 800 }).collect()] {
            assert!(rates.windows(2).all(|w| threshold_snr_db(w[0]) < threshold_snr_db(w[1])));
        }
    }

    #[test]
    fn interference_adds_noise_below_cca_and_holds_the_medium_above() {
        let mut m = medium(5.0);
        assert!((m.noise_dbm(6, 0) - THERMAL_NOISE_DBM).abs() < 1e-9);
        m.interferers.push(Interferer { channel: 6, power_dbm: -90.0, from_us: 100, until_us: 200 });
        assert!(m.noise_dbm(6, 150) > THERMAL_NOISE_DBM + 3.0 && m.busy_until(6, 150).is_none());
        m.interferers.push(Interferer { channel: 6, power_dbm: -60.0, from_us: 1000, until_us: 2000 });
        assert_eq!(m.busy_until(6, 1500), Some(2000));
        assert_eq!(m.busy_until(11, 1500), None, "five channels away");
        m.interferers[1].power_dbm = -70.0;
        assert!(m.busy_until(6, 1500).is_none(), "what is no 802.11 signal has to be 20 dB stronger");
        m.sources.push(Source::new("B", SourceKind::Bss { channel: 6, power_dbm: -70.0, duty: 1.0, burst_us: 1500 }, 0, SplitMix64::new(0)));
        assert!(m.busy_until(6, 1500).is_some(), "another BSS is heard by its preambles");
        m.sources.clear();
        assert!(m.noise_dbm(6, 2500) < THERMAL_NOISE_DBM + 0.01, "over");
    }

    #[test]
    fn a_foreign_bss_holds_the_medium_its_duty_and_a_microwave_half_of_each_mains_cycle() {
        let mut m = medium(5.0);
        for (duty, i) in [(0.25, 0u64), (0.5, 1), (0.75, 2)] {
            m.sources.clear();
            m.sources.push(Source::new("B", SourceKind::Bss { channel: 6, power_dbm: -60.0, duty, burst_us: 1500 }, 0, SplitMix64::new(i)));
            let busy = (0..200_000u64).filter(|t| m.busy_until(6, t * 10).is_some()).count() as f64 / 200_000.0;
            assert!((busy - duty).abs() < 0.03, "duty {duty}: busy {busy}");
            assert!(m.busy_until(1, 0).is_none() && m.noise_dbm(1, 0) < THERMAL_NOISE_DBM + 0.1, "five channels away");
        }
        m.sources.clear();
        m.sources.push(Source::new("oven", SourceKind::Microwave { at: Track::at(Pos::new(8.0, 0.0)), eirp_dbm: 0.0, mains_hz: 50.0 }, 1000, SplitMix64::new(0)));
        // 3 m away: 40 + 9.5 dB of path loss, the 20 MHz of channel 11 hold 4/7 of its band
        let on = m.noise_dbm(11, 1000 + 5_000);
        assert!((on - (-49.6 + 10.0 * (20.0f64 / 35.0).log10())).abs() < 0.5, "{on}");
        assert!(m.noise_dbm(11, 1000 + 15_000) < THERMAL_NOISE_DBM + 0.1, "the other half-cycle is quiet");
        assert_eq!(m.busy_until(11, 1000 + 2_000), Some(1000 + 10_000), "above CCA it holds the medium to the end of the half-cycle");
        assert!(m.noise_dbm(1, 1000 + 5_000) < THERMAL_NOISE_DBM + 0.1, "channel 1 is below its band");
    }
}
