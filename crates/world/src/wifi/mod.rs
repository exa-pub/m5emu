//! 802.11 frame helpers and a minimal access point the emulated MAC "hears". The AP beacons,
//! answers probe requests, and completes open-system authentication, association and the WPA2
//! four-way handshake; data frames go to the network behind it. [`Station`] is the station's
//! link to it, behind the [`Air`](crate::Air) seam.

pub mod phy;
pub mod profile;
pub mod rate;
mod station;
#[cfg(test)]
mod tests;

pub use station::{Station, NOISE_FLOOR_DBM, RX_DESC_HAS_DATA};
use crate::air::Phy;

pub fn mac_str(m: &[u8]) -> String { m.iter().map(|b| format!("{:02x}", b)).collect::<Vec<_>>().join(":") }

fn ies(f: &[u8], body: usize) -> Vec<(u8, &[u8])> {
    let mut v = Vec::new(); let mut i = body;
    while i + 2 <= f.len() { let (id, l) = (f[i], f[i + 1] as usize); if i + 2 + l > f.len() { break; } v.push((id, &f[i + 2..i + 2 + l])); i += 2 + l; }
    v
}
fn mgmt_body_offset(subtype: u16) -> usize { match subtype { 8 | 5 => 24 + 12, 0 => 24 + 4, 1 => 24 + 6, 11 => 24 + 6, _ => 24 } }

/// One-line description of an 802.11 frame (frame control, addresses, SSID for management frames).
pub fn describe(f: &[u8]) -> String {
    if f.len() < 24 { return format!("{} bytes (short): {:02x?}", f.len(), f); }
    let fc = u16::from_le_bytes([f[0], f[1]]);
    let (ty, st) = ((fc >> 2) & 3, (fc >> 4) & 0xf);
    let kind = match (ty, st) {
        (0, 0) => "assoc-req", (0, 1) => "assoc-resp", (0, 4) => "probe-req", (0, 5) => "probe-resp", (0, 8) => "beacon",
        (0, 10) => "disassoc", (0, 11) => "auth", (0, 12) => "deauth", (0, 13) => "action",
        (1, 11) => "rts", (1, 12) => "cts", (1, 13) => "ack", (1, 10) => "ps-poll",
        (2, 0) => "data", (2, 4) => "null", (2, 8) => "qos-data", (2, 12) => "qos-null", _ => "?",
    };
    let mut s = format!("{} bytes {} ({}/{}) a1={} a2={} a3={}", f.len(), kind, ty, st, mac_str(&f[4..10]), mac_str(&f[10..16]), mac_str(&f[16..22]));
    if ty == 0 && matches!(st, 0..=5 | 8) { for (id, d) in ies(f, mgmt_body_offset(st)) { if id == 0 { s += &format!(" ssid='{}'", String::from_utf8_lossy(d)); } } }
    if ty == 2 && st & 8 != 0 { s += &format!(" seq={}", u16::from_le_bytes([f[22], f[23]]) >> 4); }
    if ty == 2 && f.len() >= 32 { let off = if st & 8 != 0 { 26 } else { 24 }; if f.len() >= off + 8 && f[off] == 0xaa { let et = u16::from_be_bytes([f[off + 6], f[off + 7]]); s += &format!(" ethertype={:#06x}", et); } }
    s
}

/// True for a beacon frame (management subtype 8).
pub fn is_beacon(f: &[u8]) -> bool { f.len() >= 2 && f[0] & 0x0c == 0 && (f[0] >> 4) & 0xf == 8 }

/// HT Capabilities (IEEE 802.11-2020 9.4.2.55): 20 MHz, SM power save disabled, short GI in
/// 20 MHz; A-MPDU up to 65535 bytes, no minimum MPDU spacing; MCS 0-7 received.
pub const HT_CAPABILITIES_IE: &[u8] = &[45, 26, 0x2c, 0x00, 0x03, 0xff, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
/// WMM Parameter element (WMM specification 2.2.2) with hostapd's defaults for an access point's
/// stations (hostapd.conf `wmm_ac_*`): BE AIFSN 3, CW 15-1023; BK 7, 15-1023; VI 2, 7-15, TXOP
/// 3008 µs; VO 2, 3-7, TXOP 1504 µs.
pub const WMM_PARAMETER_IE: &[u8] = &[221, 24, 0x00, 0x50, 0xf2, 2, 1, 1, 0x00, 0x00,
    0x03, 0xa4, 0x00, 0x00,   // BE: ACI 0, AIFSN 3; ECWmin 4, ECWmax 10
    0x27, 0xa4, 0x00, 0x00,   // BK: ACI 1, AIFSN 7
    0x42, 0x43, 0x5e, 0x00,   // VI: ACI 2, AIFSN 2; ECW 3/4; TXOP 94 × 32 µs
    0x62, 0x32, 0x2f, 0x00];  // VO: ACI 3, AIFSN 2; ECW 2/3; TXOP 47 × 32 µs

/// RSN information element advertised in beacons and echoed in handshake message 3: WPA2-PSK, CCMP.
pub const RSN_IE: &[u8] = &[48, 20, 1, 0, 0x00, 0x0f, 0xac, 4, 1, 0, 0x00, 0x0f, 0xac, 4, 1, 0, 0x00, 0x0f, 0xac, 2, 0, 0];

#[derive(Clone, Debug)]
pub struct ApConfig {
    pub ssid: String, pub bssid: [u8; 6], pub channel: u8, pub psk: Option<String>,
    /// the link to the station: the RSSI it receives the access point at, and the PHY rate of
    /// unicast data (a fixed link until the radio medium and rate control exist)
    pub rssi_dbm: i8, pub rate: Phy,
    /// the HT MCS (one stream, 20 MHz, long guard interval) of data to an HT station
    pub mcs: u8,
    /// the access point's implementation: timers, EDCA, rate control, retries, queue limits.
    /// A `rate` or `mcs` option fixes the rate instead of the profile's rate control.
    pub profile: profile::Profile,
}

/// What a link is unless the configuration says otherwise: a strong signal, 54 Mbit/s.
pub const DEFAULT_RSSI_DBM: i8 = -40;
pub const DEFAULT_RATE: Phy = Phy::Ofdm { mbps: 54 };
pub const DEFAULT_MCS: u8 = 7;

/// A legacy rate in Mbit/s as the access point advertises them (1, 2, 5.5, 11, 6 ... 54).
pub fn parse_rate(value: &str) -> Option<Phy> {
    Some(match value {
        "1" => Phy::Dsss { rate_100kbps: 10, short_preamble: false },
        "2" => Phy::Dsss { rate_100kbps: 20, short_preamble: false },
        "5.5" => Phy::Dsss { rate_100kbps: 55, short_preamble: false },
        "11" => Phy::Dsss { rate_100kbps: 110, short_preamble: false },
        m => { let mbps: u8 = m.parse().ok()?; [6, 9, 12, 18, 24, 36, 48, 54].contains(&mbps).then_some(Phy::Ofdm { mbps })? }
    })
}

impl ApConfig {
    /// Parse the shared CLI/browser AP configuration. Unknown keys are errors so a
    /// misspelled passphrase option cannot silently configure an open network.
    pub fn parse(spec: &str) -> Result<Self, String> {
        let mut cfg = Self {
            ssid: "esp32sim".into(), bssid: [0x02, 0x53, 0x49, 0x4d, 0x00, 0x01], channel: 6, psk: None,
            rssi_dbm: DEFAULT_RSSI_DBM, rate: DEFAULT_RATE, mcs: DEFAULT_MCS, profile: profile::Profile::default(),
        };
        let mut fixed = false;
        if spec.is_empty() { return Ok(cfg); }
        for entry in spec.split(',') {
            let (key, value) = entry.split_once('=')
                .ok_or_else(|| format!("invalid WiFi option '{entry}': expected key=value"))?;
            match key {
                "ssid" => cfg.ssid = value.to_string(),
                "chan" | "channel" | "ch" => {
                    cfg.channel = value.parse::<u8>().ok().filter(|n| (1..=14).contains(n))
                        .ok_or_else(|| format!("invalid WiFi channel '{value}': expected 1 through 14"))?;
                }
                "psk" | "password" | "pass" => cfg.psk = Some(value.to_string()),
                "rssi" => {
                    cfg.rssi_dbm = value.parse::<i8>().ok().filter(|r| (-100..=-10).contains(r))
                        .ok_or_else(|| format!("invalid RSSI '{value}': expected -100 through -10 (dBm)"))?;
                }
                "mcs" => { cfg.mcs = value.parse::<u8>().ok().filter(|m| *m < 8).ok_or_else(|| format!("invalid MCS '{value}': expected 0 through 7"))?; fixed = true; }
                "rate" => { cfg.rate = parse_rate(value).ok_or_else(|| format!("invalid rate '{value}': expected 1, 2, 5.5, 11, 6, 9, 12, 18, 24, 36, 48 or 54"))?; fixed = true; }
                "profile" => cfg.profile = profile::Profile::by_name(value).ok_or_else(|| format!("unknown access point profile '{value}': expected one of {}",
                                                                                                 profile::PROFILES.iter().map(|p| p.name).collect::<Vec<_>>().join(", ")))?,
                "bssid" => {
                    let invalid = || format!("invalid WiFi BSSID '{value}': expected six hexadecimal octets");
                    let mut octets = value.split(':');
                    for byte in &mut cfg.bssid {
                        let octet = octets.next().filter(|s| s.len() == 2 && s.bytes().all(|b| b.is_ascii_hexdigit()))
                            .ok_or_else(invalid)?;
                        *byte = u8::from_str_radix(octet, 16).map_err(|_| invalid())?;
                    }
                    if octets.next().is_some() { return Err(invalid()); }
                }
                _ => return Err(format!("unknown WiFi option '{key}'")),
            }
        }
        if fixed { cfg.profile.rate_control = profile::RateControl::Fixed; }
        Ok(cfg)
    }
}

#[cfg(test)]
pub(crate) fn config_for_tests() -> ApConfig {
    ApConfig { ssid: "esp32sim".into(), bssid: [2, 0x53, 0x49, 0x4d, 0, 1], channel: 6, psk: None, rssi_dbm: DEFAULT_RSSI_DBM, rate: DEFAULT_RATE, mcs: DEFAULT_MCS, profile: profile::Profile::default() }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum StaState { Idle, Authenticated, Associated }

/// A frame the AP puts on the air, with the emulated time (µs) it should reach the station.
pub struct AirFrame { pub at_us: u64, pub frame: Vec<u8> }

/// WPA2 four-way handshake state (AP side).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WpaState {
    #[default]
    Idle,
    AwaitingMessage2,
    AwaitingMessage4,
    Installed,
}

#[derive(Default)]
pub struct Wpa {
    pub pmk: [u8; 32],
    pub anonce: [u8; 32],
    pub gtk: [u8; 16],
    pub replay: u64,
    pub state: WpaState,
}

pub struct VirtualAp {
    pub cfg: ApConfig,
    pub wpa: Wpa,
    pub state: StaState,
    pub sta: [u8; 6],
    pub aid: u16,
    pub next_beacon_us: u64,
    pub beacon_interval_us: u64,
    pub seq: u16,
    /// beacons until the next DTIM beacon
    pub dtim_count: u8,
    pub queue: Vec<AirFrame>,
    pub log: bool,
    pub stats: (u64, u64, u64),   // beacons, probe responses, data frames from the station
    pub pn: u64,                  // CCMP packet number for frames we send
    /// the station announced WMM (QoS data) and HT in its association request: the largest A-MPDU
    /// it takes (bytes), from its HT capabilities' A-MPDU parameters
    pub sta_qos: bool,
    pub sta_ampdu_max: Option<usize>,
    /// the next sequence number of QoS data, TID 0
    pub seq_tid0: u16,
    /// the block-ack agreement for TID 0: None, requested (dialog token), or its window size
    pub ba: BaState,
    /// when the ADDBA request went out
    pub ba_requested_us: u64,
    /// the name scenario commands use, where it stands, and whether it is on the air at all
    pub name: String,
    pub at: crate::radio::Track,
    pub enabled: bool,
    /// message 1 of the four-way handshake: when it goes again, and how often it went
    pub eapol_retry_at: Option<u64>,
    pub eapol_tries: u32,
    /// frames from the station whose MIC did not verify (a wrong passphrase)
    pub mic_failures: u64,
    /// the last BSS transition request's dialog token, and what the station answered (status)
    pub btm_token: u8,
    pub btm_status: Option<u8>,
    /// when the station is disassociated after a BSS transition request that said it would be
    pub btm_disassoc_at: Option<u64>,
}

/// hostapd's EAPOL-Key timers (`wpa_auth.c`: `eapol_key_timeout_first` 100 ms, then
/// `eapol_key_timeout_subseq` 1000 ms) and its retry count (`dot11RSNAConfigPairwiseUpdateCount`
/// 4); then the station is deauthenticated with reason 15 (4-way handshake timeout).
pub const EAPOL_FIRST_TIMEOUT_US: u64 = 100_000;
pub const EAPOL_TIMEOUT_US: u64 = 1_000_000;
pub const EAPOL_TRIES: u32 = 4;
pub const REASON_4WAY_HANDSHAKE_TIMEOUT: u16 = 15;
/// IEEE 802.11 reason 2, Previous authentication no longer valid: what hostapd disassociates with
/// when a BSS transition's disassociation timer runs out (sta_info.c `ap_handle_timer`).
pub const REASON_PREV_AUTH_NOT_VALID: u16 = 2;

/// The access point's transmit block-ack agreement with the station for TID 0 (IEEE 802.11-2020
/// 11.5): mac80211 starts it on the first QoS data (`minstrel_aggr_check`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BaState {
    #[default]
    None,
    Requested(u8),
    /// the window the station's ADDBA response granted
    Active(u16),
    /// the station did not answer in time, or refused: no aggregation with it
    Refused,
}

/// How long the access point waits for the ADDBA response, holding the TID's data meanwhile:
/// mac80211's `ADDBA_RESP_INTERVAL` (1 s).
pub const ADDBA_RESPONSE_US: u64 = 1_000_000;

/// The window the access point asks for in its ADDBA request: mac80211's
/// `IEEE80211_MAX_AMPDU_BUF_HT` (64).
pub const BA_WINDOW_REQUEST: u16 = 64;

impl VirtualAp {
    pub fn new(cfg: ApConfig, log: bool) -> Self {
        let mut wpa = Wpa::default();
        if let Some(psk) = &cfg.psk {
            wpa.pmk.copy_from_slice(&esp_periph::crypto::pbkdf2_sha1(psk.as_bytes(), cfg.ssid.as_bytes(), 4096, 32));
            // deterministic nonces/GTK: the emulator must replay identically run to run
            let seed = esp_periph::crypto::sha1(&[&wpa.pmk[..], &cfg.bssid[..]].concat());
            for i in 0..32 { wpa.anonce[i] = seed[i % 20] ^ (i as u8); }
            for i in 0..16 { wpa.gtk[i] = seed[(i + 3) % 20] ^ 0x5a; }
        }
        let beacon_interval_us = cfg.profile.beacon_tu as u64 * 1024;
        VirtualAp { cfg, wpa, state: StaState::Idle, sta: [0; 6], aid: 1, next_beacon_us: 100_000, beacon_interval_us, seq: 0, dtim_count: 0,
                    queue: Vec::new(), pn: 0, log, stats: (0, 0, 0), sta_qos: false, sta_ampdu_max: None, seq_tid0: 0, ba: BaState::None, ba_requested_us: 0,
                    name: "AP1".into(), at: crate::radio::Track::at_origin(), enabled: true, eapol_retry_at: None, eapol_tries: 0, mic_failures: 0, btm_token: 0, btm_status: None, btm_disassoc_at: None }
    }
    fn hdr(&mut self, fc: u16, a1: &[u8; 6], a3: &[u8; 6]) -> Vec<u8> {
        let mut f = Vec::with_capacity(128);
        f.extend_from_slice(&fc.to_le_bytes()); f.extend_from_slice(&[0, 0]);   // fc, duration
        f.extend_from_slice(a1); f.extend_from_slice(&self.cfg.bssid); f.extend_from_slice(a3);
        f.extend_from_slice(&(self.seq << 4).to_le_bytes()); self.seq = self.seq.wrapping_add(1);
        f
    }
    fn capability(&self) -> u16 { 0x0001 | if self.cfg.psk.is_some() { 0x0010 } else { 0 } | 0x0400 }   // ESS, privacy, short slot
    fn common_ies(&self, f: &mut Vec<u8>) {
        f.push(0); f.push(self.cfg.ssid.len() as u8); f.extend_from_slice(self.cfg.ssid.as_bytes());
        f.extend_from_slice(&[1, 8, 0x82, 0x84, 0x8b, 0x96, 0x0c, 0x12, 0x18, 0x24]);      // supported rates 1 2 5.5 11 (basic) 6 9 12 18
        f.extend_from_slice(&[3, 1, self.cfg.channel]);                                     // DS parameter set
        f.extend_from_slice(&[5, 4, self.dtim_count, self.cfg.profile.dtim.max(1), 0, 0]);   // TIM: DTIM count and period
        f.extend_from_slice(&[7, 6, b'S', b'E', b' ', 1, 13, 20]);                          // country
        f.extend_from_slice(&[50, 4, 0x30, 0x48, 0x60, 0x6c]);                              // extended rates 24 36 48 54
        if self.cfg.psk.is_some() { f.extend_from_slice(RSN_IE); }                          // RSN: WPA2-PSK, CCMP
        self.ht_ies(f);
    }
    /// HT capabilities, HT operation (primary channel, 20 MHz, no protection) and WMM parameters;
    /// with roaming, RM Enabled Capabilities (neighbour report, IEEE 802.11-2020 9.4.2.44) and
    /// Extended Capabilities with BSS Transition (bit 19, 9.4.2.26).
    fn ht_ies(&self, f: &mut Vec<u8>) {
        f.extend_from_slice(HT_CAPABILITIES_IE);
        f.extend_from_slice(&[61, 22, self.cfg.channel]); f.extend_from_slice(&[0; 21]);
        f.extend_from_slice(WMM_PARAMETER_IE);
        if self.cfg.profile.roaming {
            f.extend_from_slice(&[70, 5, 0x02, 0, 0, 0, 0]);
            f.extend_from_slice(&[127, 3, 0, 0, 0x08]);
        }
    }
    #[cfg(test)]
    pub fn clone_ies_for_test(&self, f: &mut Vec<u8>) { self.ht_ies(f) }
    /// A Neighbor Report element for this access point (IEEE 802.11-2020 9.4.2.36): reachable,
    /// security and key scope as ours, QoS and HT; operating class 81 (2.4 GHz, 20 MHz), PHY type
    /// HT; with `preference`, the BSS Transition Candidate Preference subelement.
    pub fn neighbor_element(&self, preference: Option<u8>) -> Vec<u8> {
        let info: u32 = 0x3 | 0x4 | 0x8 | 1 << 5 | 1 << 11;
        let mut body = Vec::with_capacity(16);
        body.extend_from_slice(&self.cfg.bssid); body.extend_from_slice(&info.to_le_bytes());
        body.extend_from_slice(&[81, self.cfg.channel, 7]);
        if let Some(p) = preference { body.extend_from_slice(&[3, 1, p]); }
        let mut e = vec![52, body.len() as u8]; e.extend(body); e
    }
    /// A Neighbor Report Response (Radio Measurement action 5, 9.6.6.7) answering `token` with
    /// these neighbour elements.
    pub fn neighbor_report(&mut self, token: u8, neighbors: &[Vec<u8>], now_us: u64) {
        let (sta, bssid) = (self.sta, self.cfg.bssid);
        let mut f = self.hdr(13 << 4, &sta, &bssid);
        f.extend_from_slice(&[5, 5, token]);
        for n in neighbors { f.extend_from_slice(n); }
        self.send(now_us + 200, f);
    }
    /// A BSS Transition Management Request (WNM action 7, 9.6.13.9): the candidate list, and
    /// disassociation imminent within `disassoc_tbtt` beacon intervals.
    pub fn btm_request(&mut self, candidates: &[Vec<u8>], disassoc_tbtt: u16, now_us: u64) {
        let (sta, bssid) = (self.sta, self.cfg.bssid);
        let mut f = self.hdr(13 << 4, &sta, &bssid);
        self.btm_token = self.btm_token.wrapping_add(1).max(1);
        f.extend_from_slice(&[10, 7, self.btm_token, 0x01 | 0x04]);           // preferred list, disassociation imminent
        f.extend_from_slice(&disassoc_tbtt.to_le_bytes()); f.push(255);           // timer, validity
        for c in candidates { f.extend_from_slice(c); }
        self.send(now_us, f);
        // hostapd: `disassoc_timer * beacon_int * 128 / 125` ms (wnm_ap.c `set_disassoc_timer`)
        if disassoc_tbtt > 0 { self.btm_disassoc_at = Some(now_us + disassoc_tbtt as u64 * self.cfg.profile.beacon_tu as u64 * 128_000 / 125); }
    }
    /// The next sequence number of QoS data, TID 0: mac80211 numbers a frame when it leaves the
    /// queue for the driver, so a frame dropped in the queue leaves no gap.
    pub fn take_qos_seq(&mut self) -> u16 { let s = self.seq_tid0; self.seq_tid0 = (s + 1) & 0xfff; s }
    /// Whether QoS data waits for the ADDBA response: mac80211 keeps a TID's frames in its pending
    /// queue until the agreement is operational (`ieee80211_tx_prep_agg`), so the first one goes
    /// with the starting sequence number the request announced. After `ADDBA_RESPONSE_US` it
    /// gives up and sends without aggregation.
    pub fn holding_for_addba(&mut self, now_us: u64) -> bool {
        if let BaState::Requested(_) = self.ba {
            if now_us.saturating_sub(self.ba_requested_us) < ADDBA_RESPONSE_US { return true; }
            self.ba = BaState::Refused;
        }
        false
    }
    /// The station is an HT station with a block-ack agreement the access point aggregates into.
    pub fn aggregating(&self) -> Option<u16> { match self.ba { BaState::Active(w) if self.sta_ampdu_max.is_some() => Some(w), _ => None } }
    /// The ADDBA request for TID 0 starting at the next QoS sequence number (IEEE 802.11-2020
    /// 9.6.4.2): immediate block ack, the window mac80211 asks for, no timeout.
    pub fn addba_request(&mut self, now_us: u64) {
        if self.ba != BaState::None || self.state != StaState::Associated { return; }
        let token = 1;
        let (sta, bssid) = (self.sta, self.cfg.bssid);
        let mut f = self.hdr(13 << 4, &sta, &bssid);
        let param = 0x0002 | (BA_WINDOW_REQUEST << 6);                               // immediate, TID 0, buffer size
        f.extend_from_slice(&[3, 0, token]);                                         // block ack, ADDBA request
        f.extend_from_slice(&param.to_le_bytes()); f.extend_from_slice(&0u16.to_le_bytes());
        f.extend_from_slice(&(self.seq_tid0 << 4).to_le_bytes());
        self.ba = BaState::Requested(token);
        self.ba_requested_us = now_us;
        self.send(now_us, f);
    }
    /// A BlockAckReq for TID 0 moving the station's window to `ssn` (IEEE 802.11-2020 9.3.1.7:
    /// compressed bitmap): after the access point gave subframes up.
    pub fn block_ack_req(&self, ssn: u16) -> Vec<u8> {
        let mut f = Vec::with_capacity(20);
        f.extend_from_slice(&0x0084u16.to_le_bytes()); f.extend_from_slice(&[0, 0]);
        f.extend_from_slice(&self.sta); f.extend_from_slice(&self.cfg.bssid);
        f.extend_from_slice(&0x0004u16.to_le_bytes());                               // compressed, TID 0
        f.extend_from_slice(&(ssn << 4).to_le_bytes());
        f
    }
    fn beacon_like(&mut self, subtype: u16, dst: &[u8; 6], now_us: u64) -> Vec<u8> {
        let bssid = self.cfg.bssid;
        let mut f = self.hdr(subtype << 4, dst, &bssid);
        f.extend_from_slice(&now_us.to_le_bytes());                                         // timestamp
        f.extend_from_slice(&self.cfg.profile.beacon_tu.to_le_bytes());                     // beacon interval (TU)
        f.extend_from_slice(&self.capability().to_le_bytes());
        self.common_ies(&mut f);
        f
    }
    /// Deauthenticate the station with `reason` (IEEE 802.11-2020 9.3.3.12): it is no longer
    /// authenticated nor associated, and the handshake stops.
    pub fn deauth(&mut self, reason: u16, now_us: u64) { self.leave(12, reason, now_us) }
    /// Disassociate the station (subtype 10) or deauthenticate it (12) with `reason`.
    fn leave(&mut self, subtype: u16, reason: u16, now_us: u64) {
        let (sta, bssid) = (self.sta, self.cfg.bssid);
        if self.state == StaState::Idle { return; }
        self.btm_disassoc_at = None;
        let mut f = self.hdr(subtype << 4, &sta, &bssid);
        f.extend_from_slice(&reason.to_le_bytes());
        self.state = StaState::Idle;
        self.wpa.state = WpaState::Idle;
        self.eapol_retry_at = None;
        self.ba = BaState::None;
        self.send(now_us, f);
    }
    fn send(&mut self, at_us: u64, frame: Vec<u8>) {
        if self.log { let d = describe(&frame); if d.contains("auth") || d.contains("assoc") || d.contains("888e") { eprintln!("[wifi] AP -> {}  hex={:02x?}", d, frame); } else { eprintln!("[wifi] AP -> {} (t+{} us)", d, at_us); } }
        self.queue.push(AirFrame { at_us, frame });
    }
    /// True when `step(now_us)` would return nothing and change nothing: no frame queued and the
    /// next beacon not yet due. Keep this next to `step`; it must follow every timer `step` has.
    #[inline]
    pub fn idle_at(&self, now_us: u64) -> bool { self.queue.is_empty() && now_us < self.next_beacon_us }
    /// Time-driven behaviour (beacons). Returns frames due at or before `now_us`.
    pub fn step(&mut self, now_us: u64) -> Vec<AirFrame> {
        if !self.enabled { self.queue.clear(); self.next_beacon_us = now_us + self.beacon_interval_us; return Vec::new(); }
        // hostapd's BSS transition disassociation timer (wnm_ap.c `set_disassoc_timer`, then
        // sta_info.c `ap_handle_timer`): disassociation with reason 2
        if self.btm_disassoc_at.is_some_and(|t| now_us >= t) {
            if self.log { eprintln!("[wifi] BSS transition: the disassociation timer ran out"); }
            self.leave(10, REASON_PREV_AUTH_NOT_VALID, now_us);
        }
        if self.wpa.state == WpaState::AwaitingMessage2 && self.eapol_retry_at.is_some_and(|t| now_us >= t) {
            if self.eapol_tries < EAPOL_TRIES {
                self.wpa.replay += 1;
                let m1 = self.eapol(0x008a, self.wpa.anonce, &[], None);
                self.send(now_us, m1);
                self.eapol_tries += 1;
                self.eapol_retry_at = Some(now_us + EAPOL_TIMEOUT_US);
            } else {
                if self.log { eprintln!("[wifi] WPA2: no valid message 2 after {} tries of message 1: deauthenticated, reason 15", self.eapol_tries); }
                self.deauth(REASON_4WAY_HANDSHAKE_TIMEOUT, now_us);
            }
        }
        let mgmt_pending = self.queue.iter().any(|a| !is_beacon(&a.frame));
        if now_us >= self.next_beacon_us && !mgmt_pending {
            self.next_beacon_us += self.beacon_interval_us;
            if self.next_beacon_us <= now_us { self.next_beacon_us = now_us + self.beacon_interval_us; }
            let b = self.beacon_like(8, &[0xff; 6], now_us); self.stats.0 += 1;
            self.dtim_count = if self.dtim_count == 0 { self.cfg.profile.dtim.max(1) - 1 } else { self.dtim_count - 1 };
            self.queue.push(AirFrame { at_us: now_us, frame: b });
        }
        let (due, later): (Vec<_>, Vec<_>) = std::mem::take(&mut self.queue).into_iter().partition(|a| a.at_us <= now_us);
        self.queue = later;
        due
    }
    /// The station transmitted `f` at `now_us`. Returns data frames (as 802.11) for the network backend.
    pub fn on_station_tx(&mut self, f: &[u8], now_us: u64) -> Option<Vec<u8>> {
        if f.len() < 24 || !self.enabled { return None; }
        let fc = u16::from_le_bytes([f[0], f[1]]);
        let (ty, st) = ((fc >> 2) & 3, (fc >> 4) & 0xf);
        let mut a2 = [0u8; 6]; a2.copy_from_slice(&f[10..16]);
        let to_us = |a1: &[u8]| a1 == [0xff; 6] || a1 == self.cfg.bssid;
        match (ty, st) {
            (0, 4) => {                                                                      // probe request: for us or wildcard?
                let ssid_ok = ies(f, 24).iter().any(|(id, d)| *id == 0 && (d.is_empty() || *d == self.cfg.ssid.as_bytes()));
                if ssid_ok && to_us(&f[4..10]) { let r = self.beacon_like(5, &a2, now_us); self.stats.1 += 1; self.send(now_us + 1500, r); }
            }
            (0, 11) if f.len() >= 30 && to_us(&f[4..10]) => {                                // authentication (open system)
                let (alg, seq) = (u16::from_le_bytes([f[24], f[25]]), u16::from_le_bytes([f[26], f[27]]));
                if self.log { eprintln!("[wifi] station AUTH req alg={} seq={} status={} hex={:02x?}", alg, seq, u16::from_le_bytes([f[28],f[29]]), f); }
                if alg == 0 && seq == 1 {
                    self.sta = a2; self.state = StaState::Authenticated;
                    let mut r = self.hdr(11 << 4, &a2, &self.cfg.bssid.clone());
                    r.extend_from_slice(&[0, 0, 2, 0, 0, 0]);                                // open, seq 2, status success
                    self.send(now_us + 300, r);
                }
            }
            (0, 0) | (0, 2) if to_us(&f[4..10]) && self.state != StaState::Idle => {         // (re)association request
                self.state = StaState::Associated;
                let body = if st == 2 { 24 + 10 } else { 24 + 4 };
                let offered = ies(f, body);
                self.sta_qos = offered.iter().any(|(id, d)| *id == 221 && d.starts_with(&[0x00, 0x50, 0xf2, 2, 0]));
                // HT capabilities: A-MPDU parameters bits 1:0 are the exponent, 2^(13 + e) - 1 bytes
                self.sta_ampdu_max = offered.iter().find(|(id, d)| *id == 45 && d.len() >= 3).filter(|_| self.sta_qos).map(|(_, d)| (1usize << (13 + (d[2] & 3))) - 1);
                self.ba = BaState::None;
                let mut r = self.hdr(1 << 4, &a2, &self.cfg.bssid.clone());
                r.extend_from_slice(&self.capability().to_le_bytes()); r.extend_from_slice(&[0, 0]); r.extend_from_slice(&(0xc000 | self.aid).to_le_bytes());
                r.extend_from_slice(&[1, 8, 0x82, 0x84, 0x8b, 0x96, 0x0c, 0x12, 0x18, 0x24]); r.extend_from_slice(&[50, 4, 0x30, 0x48, 0x60, 0x6c]);
                self.ht_ies(&mut r);
                self.send(now_us + 300, r);
                if self.cfg.psk.is_some() {                       // WPA2: start the four-way handshake
                    self.wpa.replay += 1;
                    let m1 = self.eapol(0x008a, self.wpa.anonce, &[], None);
                    self.send(now_us + 30_000, m1);
                    self.wpa.state = WpaState::AwaitingMessage2;
                    self.eapol_tries = 1;
                    self.eapol_retry_at = Some(now_us + 30_000 + EAPOL_FIRST_TIMEOUT_US);
                }
            }
            (0, 12) | (0, 10) if to_us(&f[4..10]) => { self.state = StaState::Idle; self.ba = BaState::None; self.wpa.state = WpaState::Idle; self.eapol_retry_at = None; }
            (0, 13) if to_us(&f[4..10]) && f.len() >= 27 && f[24] == 3 => self.on_block_ack_action(f, now_us),
            // a BSS Transition Management Response (WNM action 8): its status (0 accept)
            (0, 13) if to_us(&f[4..10]) && f.len() >= 28 && f[24] == 10 && f[25] == 8 => {
                self.btm_status = Some(f[27]);
                if self.log { eprintln!("[wifi] BSS transition response: status {}", f[27]); }
            }
            (2, _) if self.state == StaState::Associated && f[4..10] == self.cfg.bssid => {  // data to the DS
                if st == 4 || st == 12 { return None; }                                       // null frames (power save)
                let hdr = if st & 8 != 0 { 26 } else { 24 };
                // Protected frame: the MAC would have encrypted in place, so the descriptor holds
                // plaintext framed by an 8-byte CCMP header and 8 bytes of MIC space. Take those off.
                let plain;
                let f: &[u8] = if fc & 0x4000 != 0 && f.len() > hdr + 16 {
                    let mut v = Vec::with_capacity(f.len() - 16);
                    v.extend_from_slice(&f[..hdr]);
                    v.extend_from_slice(&f[hdr + 8..f.len() - 8]);
                    v[1] &= !0x40;                                                             // clear the protected bit
                    plain = v; &plain
                } else { f };
                if f.len() > hdr + 8 && f[hdr] == 0xaa && f[hdr + 6] == 0x88 && f[hdr + 7] == 0x8e {
                    self.on_eapol(&f[hdr + 8..], now_us);
                    return None;
                }
                self.stats.2 += 1; return Some(f.to_vec());
            }
            _ => {}
        }
        None
    }
    /// Block Ack action frames from the station (IEEE 802.11-2020 9.6.4): the answer to our ADDBA
    /// request, a DELBA, and the station's own ADDBA requests, which this access point declines
    /// (status 37): the station then sends no A-MPDUs, whose transmit path is not modelled.
    fn on_block_ack_action(&mut self, f: &[u8], now_us: u64) {
        let mut a2 = [0u8; 6]; a2.copy_from_slice(&f[10..16]);
        match f[25] {
            0 if f.len() >= 33 => {
                let (token, param) = (f[26], u16::from_le_bytes([f[27], f[28]]));
                let bssid = self.cfg.bssid;
                let mut r = self.hdr(13 << 4, &a2, &bssid);
                r.extend_from_slice(&[3, 1, token]); r.extend_from_slice(&37u16.to_le_bytes());
                r.extend_from_slice(&param.to_le_bytes()); r.extend_from_slice(&0u16.to_le_bytes());
                self.send(now_us + 100, r);
            }
            1 if f.len() >= 33 => {
                let (status, param) = (u16::from_le_bytes([f[27], f[28]]), u16::from_le_bytes([f[29], f[30]]));
                if let BaState::Requested(t) = self.ba {
                    if t == f[26] && param >> 2 & 0xf == 0 {
                        // a buffer size of 0 leaves it to the originator (9.4.1.14)
                        let size = param >> 6;
                        self.ba = if status == 0 { BaState::Active(if size == 0 { BA_WINDOW_REQUEST } else { size.min(BA_WINDOW_REQUEST) }) } else { BaState::Refused };
                        if self.log { eprintln!("[wifi] ADDBA response: status {status}, window {size}"); }
                    }
                }
            }
            2 => { if f.len() >= 28 && (u16::from_le_bytes([f[26], f[27]]) >> 12) == 0 { self.ba = BaState::None; } }
            _ => {}
        }
    }

    /// Build an EAPOL-Key frame (802.1X over LLC/SNAP in an 802.11 data frame from the DS).
    fn eapol(&mut self, key_info: u16, nonce: [u8; 32], key_data: &[u8], mic_key: Option<&[u8]>) -> Vec<u8> {
        let mut body = Vec::with_capacity(99 + key_data.len());
        body.push(2);                                                    // 802.1X-2004
        body.push(3);                                                    // EAPOL-Key
        body.extend_from_slice(&((95 + key_data.len()) as u16).to_be_bytes());
        body.push(2);                                                    // RSN key descriptor
        body.extend_from_slice(&key_info.to_be_bytes());
        body.extend_from_slice(&16u16.to_be_bytes());                    // key length (CCMP)
        body.extend_from_slice(&self.wpa.replay.to_be_bytes());
        body.extend_from_slice(&nonce);
        body.extend_from_slice(&[0u8; 16]);                              // key IV
        body.extend_from_slice(&[0u8; 8]);                               // key RSC
        body.extend_from_slice(&[0u8; 8]);                               // key ID
        let mic_at = body.len();
        body.extend_from_slice(&[0u8; 16]);
        body.extend_from_slice(&(key_data.len() as u16).to_be_bytes());
        body.extend_from_slice(key_data);
        if let Some(kck) = mic_key {
            let m = esp_periph::crypto::hmac_sha1(kck, &body);
            body[mic_at..mic_at + 16].copy_from_slice(&m[..16]);
        }
        let sta = self.sta; let bssid = self.cfg.bssid;
        let mut f = self.hdr(0x0208, &sta, &bssid);                      // data, from-DS
        f[16..22].copy_from_slice(&bssid);
        f.extend_from_slice(&[0xaa, 0xaa, 0x03, 0, 0, 0, 0x88, 0x8e]);
        f.extend_from_slice(&body);
        f
    }

    /// Handle an EAPOL-Key frame from the station (messages 2 and 4 of the handshake).
    fn on_eapol(&mut self, body: &[u8], now_us: u64) {
        if body.len() < 99 || body[1] != 3 { return; }
        // the MIC covers exactly the 802.1X frame; the 802.11 payload can carry trailing bytes
        let n = 4 + u16::from_be_bytes([body[2], body[3]]) as usize;
        let Some(body) = body.get(..n).filter(|b| b.len() >= 99) else { return; };
        let key_data_len = u16::from_be_bytes([body[97], body[98]]) as usize;
        if 99 + key_data_len != body.len() { return; }
        let key_info = u16::from_be_bytes([body[5], body[6]]);
        let has_mic = key_info & 0x0100 != 0;
        let secure = key_info & 0x0200 != 0;
        if !has_mic { return; }
        if !secure && self.wpa.state == WpaState::AwaitingMessage2 {
            // message 2: take the SNonce and derive the pairwise key
            let mut snonce = [0u8; 32]; snonce.copy_from_slice(&body[17..49]);
            let (aa, spa) = (self.cfg.bssid, self.sta);
            let (lo_mac, hi_mac) = if aa <= spa { (aa, spa) } else { (spa, aa) };
            let (an, sn) = (self.wpa.anonce, snonce);
            let (lo_n, hi_n) = if an <= sn { (an, sn) } else { (sn, an) };
            let mut data = Vec::with_capacity(76);
            data.extend_from_slice(&lo_mac); data.extend_from_slice(&hi_mac);
            data.extend_from_slice(&lo_n); data.extend_from_slice(&hi_n);
            let ptk = esp_periph::crypto::prf(&self.wpa.pmk, "Pairwise key expansion", &data, 384);
            // self-check: recompute the station's own MIC over message 2. If this matches, the PMK,
            // the PTK derivation and the MIC scope are all right and any later failure is elsewhere.
            {
                let mut probe = body.to_vec();
                let mic_at = 81;
                let mut recv = [0u8; 16]; recv.copy_from_slice(&probe[mic_at..mic_at + 16]);
                for b in probe[mic_at..mic_at + 16].iter_mut() { *b = 0; }
                let calc = esp_periph::crypto::hmac_sha1(&ptk[0..16], &probe);
                if self.log {
                    eprintln!("[wifi] WPA2 msg2: PTK derived, station MIC {} (recv {:02x?} calc {:02x?})",
                              if calc[..16] == recv { "VERIFIED" } else { "MISMATCH" }, &recv[..4], &calc[..4]);
                }
                // a MIC that does not verify means another passphrase: hostapd drops the message
                // ("invalid MIC in msg 2/4") and message 1 goes again on its timer
                if calc[..16] != recv { self.mic_failures += 1; return; }
            }
            self.eapol_retry_at = None;

            // message 3: RSN IE + the group key, wrapped with the KEK
            let mut kd = Vec::new();
            kd.extend_from_slice(RSN_IE);
            kd.extend_from_slice(&[0xdd, 22, 0x00, 0x0f, 0xac, 0x01, 0x01, 0x00]);   // GTK KDE, key id 1
            kd.extend_from_slice(&self.wpa.gtk);
            if kd.len() % 8 != 0 { kd.push(0xdd); while kd.len() % 8 != 0 { kd.push(0); } }   // pad: one 0xDD then zeros
            let mut kek = [0u8; 16]; kek.copy_from_slice(&ptk[16..32]);
            let wrapped = esp_periph::crypto::aes_key_wrap(&kek, &kd);
            self.wpa.replay += 1;
            let anonce = self.wpa.anonce;
            let m3 = self.eapol(0x13ca, anonce, &wrapped, Some(&ptk[..16]));
            self.send(now_us + 2_000, m3);
            self.wpa.state = WpaState::AwaitingMessage4;
        } else if secure && self.wpa.state == WpaState::AwaitingMessage4 {
            self.wpa.state = WpaState::Installed;
            if self.log { eprintln!("[wifi] WPA2 four-way handshake complete"); }
        }
    }

    /// Wrap an Ethernet frame from the network backend into an 802.11 data frame from the DS.
    pub fn data_from_ds(&mut self, eth: &[u8]) -> Option<Vec<u8>> {
        if self.state != StaState::Associated || eth.len() < 14 { return None; }
        let mut dst = [0u8; 6]; dst.copy_from_slice(&eth[0..6]); let mut src = [0u8; 6]; src.copy_from_slice(&eth[6..12]);
        let bssid = self.cfg.bssid;
        // Once the keys are installed the frame must look encrypted: protected bit, CCMP header and
        // room for the MIC. The payload stays in the clear — as far as firmware is concerned the MAC
        // decrypted it in place.
        let protected = if self.wpa.state == WpaState::Installed { 0x4000 } else { 0 };
        let ccmp_hdr = protected != 0;
        // a QoS station gets unicast data as QoS data, TID 0 (best effort), with its own sequence
        // numbers: the ones the block-ack window counts
        let qos = self.sta_qos && dst[0] & 1 == 0;
        let mut f = self.hdr((2 << 2) | if qos { 0x80 } else { 0 } | 0x0200 | protected, &dst, &src);   // (QoS) data, from-DS
        f[16..22].copy_from_slice(&src); f[10..16].copy_from_slice(&bssid);
        if qos {
            // the sequence number comes when the frame first leaves the queue (`take_qos_seq`)
            self.seq = self.seq.wrapping_sub(1);                                                 // not from the shared counter
            f[22..24].copy_from_slice(&[0, 0]);
            f.extend_from_slice(&[0, 0]);                                                        // QoS control: TID 0, normal ack
        }
        if ccmp_hdr {
            // CCMP header, as the hardware would leave it after decrypting in place
            self.pn += 1;
            let pn = self.pn;
            let keyid = if dst[0] & 1 != 0 { 1 } else { 0 };                                    // group frames use the GTK
            f.extend_from_slice(&[pn as u8, (pn >> 8) as u8, 0, 0x20 | (keyid << 6),
                                  (pn >> 16) as u8, (pn >> 24) as u8, (pn >> 32) as u8, (pn >> 40) as u8]);
        }
        f.extend_from_slice(&[0xaa, 0xaa, 0x03, 0, 0, 0]); f.extend_from_slice(&eth[12..14]);  // LLC/SNAP
        f.extend_from_slice(&eth[14..]);
        if ccmp_hdr { f.extend_from_slice(&[0u8; 8]); }                                         // MIC space
        Some(f)
    }
}

/// 802.11 data frame (to the DS) -> Ethernet frame.
pub fn data_to_eth(f: &[u8]) -> Option<Vec<u8>> {
    if f.len() < 2 { return None; }
    let fc = u16::from_le_bytes([f[0], f[1]]); let st = (fc >> 4) & 0xf;
    let hdr = if st & 8 != 0 { 26 } else { 24 };
    if f.len() < hdr + 8 || f[hdr] != 0xaa { return None; }
    let mut e = Vec::with_capacity(f.len());
    e.extend_from_slice(&f[16..22]);   // dst = addr3
    e.extend_from_slice(&f[10..16]);   // src = addr2
    e.extend_from_slice(&f[hdr + 6..hdr + 8]);
    e.extend_from_slice(&f[hdr + 8..]);
    Some(e)
}

/// FCS (CRC-32) as the MAC appends it.
pub fn fcs(data: &[u8]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for &b in data { crc ^= b as u32; for _ in 0..8 { crc = if crc & 1 != 0 { (crc >> 1) ^ 0xedb8_8320 } else { crc >> 1 }; } }
    !crc
}
