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
/// Key data is padded for the key wrap to 8 octets, with 0xdd and zeros (IEEE 802.11-2020 12.7.2).
fn pad_key_data(kd: &mut Vec<u8>) { if kd.len() % 8 != 0 { kd.push(0xdd); kd.resize(kd.len().next_multiple_of(8), 0); } }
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
    if ty == 2 && f[1] & 0x80 != 0 && st & 8 != 0 { s += " +HTC"; }
    if ty == 2 && f.len() >= 32 { let off = data_header_len(u16::from_le_bytes([f[0], f[1]])); if f.len() >= off + 8 && f[off] == 0xaa { let et = u16::from_be_bytes([f[off + 6], f[off + 7]]); s += &format!(" ethertype={:#06x}", et); } }
    s
}

/// A 20 MHz channel this access point can run on: 1-14 in 2.4 GHz; in 5 GHz 36-64 and 100-144
/// in steps of 4, and 149-177 (149 + 4n; IEEE 802.11-2020 annex E, operating classes 115-125).
pub fn valid_channel(n: u8) -> bool {
    (1..=14).contains(&n) || ((36..=64).contains(&n) || (100..=144).contains(&n)) && n % 4 == 0 || (149..=177).contains(&n) && (n - 149) % 4 == 0
}
/// A 5 GHz channel: no DSSS/CCK there.
pub fn band5(channel: u8) -> bool { channel > 14 }

/// True for a beacon frame (management subtype 8).
pub fn is_beacon(f: &[u8]) -> bool { f.len() >= 2 && f[0] & 0x0c == 0 && (f[0] >> 4) & 0xf == 8 }

/// HT Capabilities (IEEE 802.11-2020 9.4.2.55): 20 MHz, SM power save disabled, short GI in
/// 20 MHz; A-MPDU up to 65535 bytes, no minimum MPDU spacing; MCS 0-7 received.
pub const HT_CAPABILITIES_IE: &[u8] = &[45, 26, 0x2c, 0x00, 0x03, 0xff, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
/// HE Capabilities (IEEE 802.11ax-2021 9.4.2.248, element 255 extension 35) of an MT7915 access
/// point in 2.4 GHz as mt76 sets them (`mt7915_init_he_caps`, Linux v6.12): MAC +HTC-HE, TWT
/// responder, BSR, OMI, A-MPDU length exponent extension 3, BQR, A-MSDU in A-MPDU, UL MU data
/// disable; PHY LDPC, STBC below 80 MHz, DCM QPSK, partial bandwidth extended range, 1024-QAM
/// in small RUs. Changed here: channel width 20 MHz only (the access point runs 20 MHz) and no
/// PPE thresholds field; MCS 0-11 on one and two streams.
pub const HE_CAPABILITIES_IE: &[u8] = &[255, 22, 35,
    0x05, 0x00, 0x08, 0x1a, 0x44, 0x10,                              // HE MAC capabilities
    0x00, 0x20, 0x0c, 0x12, 0x00, 0x00, 0x20, 0x00, 0x00, 0x0c, 0x00, // HE PHY capabilities
    0xfa, 0xff, 0xfa, 0xff];                                        // Rx / Tx HE-MCS map <= 80 MHz
/// HE Operation (9.4.2.249, extension 36) with hostapd's defaults (`hostapd_config_defaults`,
/// hostap_2_11): default PE duration 0, TXOP RTS threshold 1023 (none), BSS color disabled (the
/// color, random in hostapd, is 1 here), basic HE-MCS 0-7 on one stream (0xfffc).
pub const HE_OPERATION_IE: &[u8] = &[255, 7, 36, 0xf0, 0x3f, 0x00, 0x81, 0xfc, 0xff];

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

#[derive(Clone, Debug, emu_snap::Snap)]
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
                    cfg.channel = value.parse::<u8>().ok().filter(|&n| valid_channel(n))
                        .ok_or_else(|| format!("invalid WiFi channel '{value}': expected 1 through 14, or a 20 MHz channel of 5 GHz (36-64, 100-144, 149-177)"))?;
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

#[derive(Clone, Copy, PartialEq, Eq, Debug, emu_snap::Snap)]
pub enum StaState { Idle, Authenticated, Associated }

/// A frame the AP puts on the air, with the emulated time (µs) it should reach the station.
#[derive(emu_snap::Snap)]
pub struct AirFrame { pub at_us: u64, pub frame: Vec<u8> }

/// WPA2 four-way handshake state (AP side).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, emu_snap::Snap)]
pub enum WpaState {
    #[default]
    Idle,
    AwaitingMessage2,
    AwaitingMessage4,
    Installed,
}

#[derive(Default, emu_snap::Snap)]
pub struct Wpa {
    pub pmk: [u8; 32],
    pub anonce: [u8; 32],
    pub gtk: [u8; 16],
    pub replay: u64,
    pub state: WpaState,
    /// the station chose FT-PSK: keys from the FT hierarchy, EAPOL-Key descriptor version 3
    pub ft: Option<FtKeys>,
    /// the pairwise temporal key, once derived: the captured air is encrypted under it (`capture`)
    pub tk: Option<[u8; 16]>,
    /// the confirmation and encryption keys of the installed handshake
    pub kck_kek: Option<[u8; 32]>,
    /// the group key's ID, 1 or 2: a rekey uses the other
    pub gtk_id: u8,
    /// a group key handshake under way: the new key, message 1's tries and when it goes again
    pub rekey: Option<([u8; 16], u32, u64)>,
}

/// The FT key hierarchy of one station (IEEE 802.11-2020 12.7.1.7; hostapd `wpa_derive_pmk_r0`,
/// `wpa_derive_pmk_r1`, `wpa_pmk_r1_to_ptk`).
#[derive(Clone, Default, emu_snap::Snap)]
pub struct FtKeys {
    pub r0kh_id: Vec<u8>,
    pub pmk_r0_name: [u8; 16],
    pub pmk_r1: [u8; 32],
    pub pmk_r1_name: [u8; 16],
    pub snonce: [u8; 32],
    /// KCK, KEK and TK, 16 bytes each, once the nonces are known
    pub ptk: Vec<u8>,
}

/// The mobility domain every FT access point of the world belongs to (hostapd.conf
/// `mobility_domain`; any two octets).
pub const MOBILITY_DOMAIN: [u8; 2] = [0x4d, 0x35];
/// AKM suites 00-0F-AC:2 (PSK) and :4 (FT-PSK)
const AKM_PSK: [u8; 4] = [0x00, 0x0f, 0xac, 2];
const AKM_FT_PSK: [u8; 4] = [0x00, 0x0f, 0xac, 4];
/// Status codes: invalid PMKID (53), invalid MDE (54), invalid FTE (55) (IEEE 802.11-2020 9.4.1.9)
const STATUS_INVALID_PMKID: u16 = 53;
const STATUS_INVALID_MDE: u16 = 54;
const STATUS_INVALID_FTE: u16 = 55;
/// hostapd's defaults for `reassociation_deadline` (1000 TU) and `ft_r0_key_lifetime` (seconds)
const FT_REASSOC_DEADLINE_TU: u32 = 1000;
const FT_R0_KEY_LIFETIME_S: u32 = 1_209_600;

/// PMK-R0 and PMKR0Name from the PSK (XXKey), and from them PMK-R1 and PMKR1Name for `r1kh_id`.
pub fn ft_keys(pmk: &[u8; 32], ssid: &[u8], r0kh_id: &[u8], r1kh_id: &[u8; 6], sta: &[u8; 6]) -> FtKeys {
    use esp_periph::crypto::{kdf_sha256, sha256};
    let mut ctx = vec![ssid.len() as u8]; ctx.extend_from_slice(ssid); ctx.extend_from_slice(&MOBILITY_DOMAIN);
    ctx.push(r0kh_id.len() as u8); ctx.extend_from_slice(r0kh_id); ctx.extend_from_slice(sta);
    let r0 = kdf_sha256(pmk, "FT-R0", &ctx, 384);
    let mut k = FtKeys { r0kh_id: r0kh_id.to_vec(), ..Default::default() };
    k.pmk_r0_name.copy_from_slice(&sha256(&[b"FT-R0N".as_slice(), &r0[32..48]].concat())[..16]);
    k.pmk_r1.copy_from_slice(&kdf_sha256(&r0[..32], "FT-R1", &[&r1kh_id[..], &sta[..]].concat(), 256));
    k.pmk_r1_name.copy_from_slice(&sha256(&[b"FT-R1N".as_slice(), &k.pmk_r0_name, &r1kh_id[..], &sta[..]].concat())[..16]);
    k
}

/// PTK = KDF-384(PMK-R1, "FT-PTK", SNonce || ANonce || BSSID || STA-ADDR): KCK, KEK, TK.
pub fn ft_ptk(pmk_r1: &[u8; 32], snonce: &[u8; 32], anonce: &[u8; 32], bssid: &[u8; 6], sta: &[u8; 6]) -> Vec<u8> {
    esp_periph::crypto::kdf_sha256(pmk_r1, "FT-PTK", &[&snonce[..], &anonce[..], &bssid[..], &sta[..]].concat(), 384)
}

/// The FTE MIC (IEEE 802.11-2020 13.8.4, 13.8.5; hostapd `wpa_ft_mic`): AES-128-CMAC with the KCK
/// over STA address, AP address, transaction sequence number, RSNE, MDE and the FTE with its MIC
/// field zeroed.
pub fn ft_mic(kck: &[u8], sta: &[u8; 6], ap: &[u8; 6], seq: u8, rsne: &[u8], mde: &[u8], fte: &[u8]) -> [u8; 16] {
    let mut d = Vec::with_capacity(13 + rsne.len() + mde.len() + fte.len());
    d.extend_from_slice(sta); d.extend_from_slice(ap); d.push(seq);
    d.extend_from_slice(rsne); d.extend_from_slice(mde);
    let mut f = fte.to_vec();
    if f.len() >= 20 { f[4..20].fill(0); }
    d.extend_from_slice(&f);
    let mut k = [0u8; 16]; k.copy_from_slice(&kck[..16]);
    esp_periph::crypto::aes128_cmac(&k, &d)
}

/// The FTE (9.4.2.46): MIC control (element count in its second octet), MIC, ANonce, SNonce, then
/// the R1KH-ID, R0KH-ID and further subelements (hostapd `wpa_write_ftie`).
pub fn fte(count: u8, anonce: Option<&[u8; 32]>, snonce: Option<&[u8; 32]>, r1kh: &[u8; 6], r0kh: &[u8], extra: &[u8]) -> Vec<u8> {
    let mut b = vec![0, count];
    b.extend_from_slice(&[0; 16]);
    b.extend_from_slice(anonce.unwrap_or(&[0; 32])); b.extend_from_slice(snonce.unwrap_or(&[0; 32]));
    b.extend_from_slice(&[1, 6]); b.extend_from_slice(r1kh);
    b.push(3); b.push(r0kh.len() as u8); b.extend_from_slice(r0kh);
    b.extend_from_slice(extra);
    let mut e = vec![55, b.len() as u8]; e.extend(b); e
}

/// The RSNE, its AKM suites and PMKIDs (9.4.2.24).
#[derive(emu_snap::Snap)]
pub struct Rsne { pub akms: Vec<[u8; 4]>, pub pmkids: Vec<[u8; 16]> }
pub fn parse_rsne(d: &[u8]) -> Option<Rsne> {
    let mut p = 6;                                                    // version, group cipher
    let n = u16::from_le_bytes(d.get(p..p + 2)?.try_into().ok()?) as usize; p += 2 + 4 * n;
    let n = u16::from_le_bytes(d.get(p..p + 2)?.try_into().ok()?) as usize; p += 2;
    let akms = (0..n).filter_map(|i| d.get(p + 4 * i..p + 4 * i + 4).and_then(|s| s.try_into().ok())).collect();
    p += 4 * n + 2;                                                   // RSN capabilities
    let pmkids = match d.get(p..p + 2) {
        Some(c) => { let n = u16::from_le_bytes([c[0], c[1]]) as usize; (0..n).filter_map(|i| d.get(p + 2 + 16 * i..p + 18 + 16 * i).and_then(|s| s.try_into().ok())).collect() }
        None => Vec::new(),
    };
    Some(Rsne { akms, pmkids })
}

#[derive(emu_snap::Snap)]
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
    /// what the next beacon's TIM says: frames for the station, group frames, buffered while it
    /// dozes (the station's link sets them); and that a DTIM beacon just went
    pub tim_unicast: bool,
    pub tim_group: bool,
    pub dtim_sent: bool,
    pub queue: Vec<AirFrame>,
    pub log: bool,
    pub stats: (u64, u64, u64),   // beacons, probe responses, data frames from the station
    pub pn: u64,                  // CCMP packet number for frames we send
    /// the station announced WMM (QoS data) and HT in its association request: the largest A-MPDU
    /// it takes (bytes), from its HT capabilities' A-MPDU parameters
    pub sta_qos: bool,
    pub sta_ampdu_max: Option<usize>,
    /// what of HT the station and the access point share (its HT capabilities: MCS it receives,
    /// short GI in 20 MHz; this access point sets short GI 20 itself), for the rate control
    pub sta_caps: rate::StaCaps,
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
/// Group key handshake timeout.
pub const REASON_GROUP_KEY_TIMEOUT: u16 = 16;
/// IEEE 802.11 reason 2, Previous authentication no longer valid: what hostapd disassociates with
/// when a BSS transition's disassociation timer runs out (sta_info.c `ap_handle_timer`).
pub const REASON_PREV_AUTH_NOT_VALID: u16 = 2;

/// The access point's transmit block-ack agreement with the station for TID 0 (IEEE 802.11-2020
/// 11.5): mac80211 starts it on the first QoS data (`minstrel_aggr_check`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, emu_snap::Snap)]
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
        let mut wpa = Wpa { gtk_id: 1, ..Default::default() };
        if let Some(psk) = &cfg.psk {
            wpa.pmk.copy_from_slice(&esp_periph::crypto::pbkdf2_sha1(psk.as_bytes(), cfg.ssid.as_bytes(), 4096, 32));
            // deterministic nonces/GTK: the emulator must replay identically run to run
            let seed = esp_periph::crypto::sha1(&[&wpa.pmk[..], &cfg.bssid[..]].concat());
            for i in 0..32 { wpa.anonce[i] = seed[i % 20] ^ (i as u8); }
            for i in 0..16 { wpa.gtk[i] = seed[(i + 3) % 20] ^ 0x5a; }
        }
        let beacon_interval_us = cfg.profile.beacon_tu as u64 * 1024;
        VirtualAp { cfg, wpa, state: StaState::Idle, sta: [0; 6], aid: 1, next_beacon_us: 100_000, beacon_interval_us, seq: 0, dtim_count: 0, tim_unicast: false, tim_group: false, dtim_sent: false,
                    queue: Vec::new(), pn: 0, log, stats: (0, 0, 0), sta_qos: false, sta_ampdu_max: None, sta_caps: rate::StaCaps::default(), seq_tid0: 0, ba: BaState::None, ba_requested_us: 0,
                    name: "AP1".into(), at: crate::radio::Track::at_origin(), enabled: true, eapol_retry_at: None, eapol_tries: 0, mic_failures: 0, btm_token: 0, btm_status: None, btm_disassoc_at: None }
    }
    fn hdr(&mut self, fc: u16, a1: &[u8; 6], a3: &[u8; 6]) -> Vec<u8> {
        let mut f = Vec::with_capacity(128);
        f.extend_from_slice(&fc.to_le_bytes()); f.extend_from_slice(&[0, 0]);   // fc, duration
        f.extend_from_slice(a1); f.extend_from_slice(&self.cfg.bssid); f.extend_from_slice(a3);
        f.extend_from_slice(&(self.seq << 4).to_le_bytes()); self.seq = self.seq.wrapping_add(1);
        f
    }
    /// 802.11r is on: a secured network with the fast-transition profile.
    pub fn ft(&self) -> bool { self.cfg.profile.fast_transition && self.cfg.psk.is_some() }
    /// The RSNE: CCMP, PSK and with 802.11r FT-PSK, and a PMKID when given (PMKR0Name or
    /// PMKR1Name in the FT frames, hostapd `wpa_write_rsn_ie`).
    fn rsn_ie(&self, pmkid: Option<&[u8; 16]>) -> Vec<u8> {
        if !self.ft() && pmkid.is_none() { return RSN_IE.to_vec(); }
        let mut b = vec![1, 0, 0x00, 0x0f, 0xac, 4, 1, 0, 0x00, 0x0f, 0xac, 4];
        if self.ft() { b.extend_from_slice(&[2, 0]); b.extend_from_slice(&AKM_PSK); b.extend_from_slice(&AKM_FT_PSK); }
        else { b.extend_from_slice(&[1, 0]); b.extend_from_slice(&AKM_PSK); }
        b.extend_from_slice(&[0, 0]);
        if let Some(id) = pmkid { b.extend_from_slice(&[1, 0]); b.extend_from_slice(id); }
        let mut e = vec![48, b.len() as u8]; e.extend(b); e
    }
    /// The Mobility Domain element (9.4.2.45): the MDID, FT over the air only.
    fn mde(&self) -> Vec<u8> { vec![54, 3, MOBILITY_DOMAIN[0], MOBILITY_DOMAIN[1], 0] }
    /// This access point's R0KH-ID (hostapd.conf `nas_identifier`) and R1KH-ID (its BSSID).
    fn r0kh_id(&self) -> Vec<u8> { format!("{}.m5emu", self.name.to_lowercase()).into_bytes() }
    fn capability(&self) -> u16 { 0x0001 | if self.cfg.psk.is_some() { 0x0010 } else { 0 } | 0x0400 }   // ESS, privacy, short slot
    /// Supported Rates (`ext` false) or Extended Supported Rates: in 2.4 GHz 1, 2, 5.5 and 11
    /// (basic), 6, 9, 12, 18, then 24, 36, 48, 54; in 5 GHz the OFDM rates with 6, 12 and 24 basic
    /// (hostapd's defaults for 802.11g and 802.11a).
    fn rate_ies(&self, f: &mut Vec<u8>, ext: bool) {
        match (band5(self.cfg.channel), ext) {
            (false, false) => f.extend_from_slice(&[1, 8, 0x82, 0x84, 0x8b, 0x96, 0x0c, 0x12, 0x18, 0x24]),
            (false, true) => f.extend_from_slice(&[50, 4, 0x30, 0x48, 0x60, 0x6c]),
            (true, false) => f.extend_from_slice(&[1, 8, 0x8c, 0x12, 0x98, 0x24, 0xb0, 0x48, 0x60, 0x6c]),
            (true, true) => {}
        }
    }
    fn common_ies(&self, f: &mut Vec<u8>) {
        f.push(0); f.push(self.cfg.ssid.len() as u8); f.extend_from_slice(self.cfg.ssid.as_bytes());
        self.rate_ies(f, false);
        // DS parameter set, which hostapd puts only into 2.4 GHz frames (`hostapd_eid_ds_params`)
        if !band5(self.cfg.channel) { f.extend_from_slice(&[3, 1, self.cfg.channel]); }
        // TIM (9.4.2.5): DTIM count and period; bitmap control bit 0, group frames buffered (at a
        // DTIM); the partial virtual bitmap from octet 0, the station's AID bit when frames for it
        // wait in the power-save buffer
        let pvb = if self.tim_unicast { 1u8 << (self.aid % 8) } else { 0 };
        f.extend_from_slice(&[5, 4, self.dtim_count, self.cfg.profile.dtim.max(1), u8::from(self.tim_group && self.dtim_count == 0), pvb]);
        // country: channels 1-13 at 20 dBm, or in 5 GHz 36-64 at 23 dBm (**guess** at the triplets)
        if band5(self.cfg.channel) { f.extend_from_slice(&[7, 6, b'S', b'E', b' ', 36, 8, 23]); } else { f.extend_from_slice(&[7, 6, b'S', b'E', b' ', 1, 13, 20]); }
        self.rate_ies(f, true);
        if self.cfg.psk.is_some() { f.extend_from_slice(&self.rsn_ie(None)); }              // RSN: WPA2-PSK (and FT-PSK), CCMP
        if self.ft() { f.extend_from_slice(&self.mde()); }
        self.ht_ies(f);
    }
    /// HT capabilities, HT operation (primary channel, 20 MHz, no protection) and WMM parameters;
    /// with roaming, RM Enabled Capabilities (neighbour report, IEEE 802.11-2020 9.4.2.44) and
    /// Extended Capabilities with BSS Transition (bit 19, 9.4.2.26).
    fn ht_ies(&self, f: &mut Vec<u8>) {
        f.extend_from_slice(HT_CAPABILITIES_IE);
        f.extend_from_slice(&[61, 22, self.cfg.channel]); f.extend_from_slice(&[0; 21]);
        if self.cfg.profile.he { f.extend_from_slice(HE_CAPABILITIES_IE); f.extend_from_slice(HE_OPERATION_IE); }
        f.extend_from_slice(WMM_PARAMETER_IE);
        if self.cfg.profile.roaming {
            f.extend_from_slice(&[70, 5, 0x02, 0, 0, 0, 0]);
            f.extend_from_slice(&[127, 3, 0, 0, 0x08]);
        }
    }
    #[cfg(test)]
    pub fn clone_ies_for_test(&self, f: &mut Vec<u8>) { self.ht_ies(f) }
    #[cfg(test)]
    pub fn common_ies_for_test(&self, f: &mut Vec<u8>) { self.common_ies(f) }
    /// A Neighbor Report element for this access point (IEEE 802.11-2020 9.4.2.36): reachable,
    /// security and key scope as ours, QoS and HT; operating class 81 (2.4 GHz, 20 MHz), PHY type
    /// HT; with `preference`, the BSS Transition Candidate Preference subelement.
    pub fn neighbor_element(&self, preference: Option<u8>) -> Vec<u8> {
        let info: u32 = 0x3 | 0x4 | 0x8 | 1 << 5 | 1 << 11 | if self.ft() { 1 << 10 } else { 0 };   // bit 10: same mobility domain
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
    /// The transmit window of the agreement and the most subframes of one A-MPDU, by the
    /// profile's rule (`profile::BaWindow`): the station's Buffer Size, or ath9k's 8 << its A-MPDU
    /// length exponent with half of it per A-MPDU.
    pub fn tx_window(&self) -> Option<(u16, usize)> {
        let w = self.aggregating()?;
        Some(match self.cfg.profile.ba_window {
            profile::BaWindow::Recipient => (w, w as usize),
            profile::BaWindow::AmpduExponent => {
                // sta_ampdu_max is 2^(13 + exponent) - 1
                let exp = self.sta_ampdu_max.map_or(0, |m| (m + 1).trailing_zeros().saturating_sub(13));
                let baw = (8u16 << exp.min(3)).min(BA_WINDOW_REQUEST);
                (baw, baw as usize / 2)
            }
        })
    }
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
        self.forget_station();
        self.send(now_us, f);
    }
    /// The station is gone: its keys, timers and the data waiting for it (mac80211
    /// `sta_info_destroy`) go with it.
    pub(super) fn forget_station(&mut self) {
        self.state = StaState::Idle;
        self.wpa.state = WpaState::Idle;
        self.wpa.rekey = None;
        self.eapol_retry_at = None;
        self.ba = BaState::None;
        self.queue.retain(|a| a.frame[0] & 0x0c == 0);
    }
    fn send(&mut self, at_us: u64, frame: Vec<u8>) {
        if self.log { let d = describe(&frame); if d.contains("auth") || d.contains("assoc") || d.contains("888e") { eprintln!("[wifi] AP -> {}  hex={:02x?}", d, frame); } else { eprintln!("[wifi] AP -> {} (t+{} us)", d, at_us); } }
        self.queue.push(AirFrame { at_us, frame });
    }
    /// When `step` next has something to do besides sending what is queued: a beacon or one of its
    /// timers. Keep this next to `step`.
    pub fn timer_us(&self) -> u64 {
        if !self.enabled { return self.next_beacon_us; }
        let eapol = self.eapol_retry_at.filter(|_| self.wpa.state == WpaState::AwaitingMessage2);
        [eapol, self.wpa.rekey.map(|r| r.2), self.btm_disassoc_at].into_iter().flatten().fold(self.next_beacon_us, u64::min)
    }
    /// Time-driven behaviour (beacons). Returns frames due at or before `now_us`.
    pub fn step(&mut self, now_us: u64) -> Vec<AirFrame> {
        if !self.enabled { self.queue.clear(); self.next_beacon_us = now_us + self.beacon_interval_us; return Vec::new(); }
        // hostapd's BSS transition disassociation timer (wnm_ap.c `set_disassoc_timer`, then
        // sta_info.c `ap_handle_timer`): disassociation with reason 2
        if self.btm_disassoc_at.is_some_and(|t| now_us >= t) {
            self.btm_disassoc_at = None;
            if self.log && self.state != StaState::Idle { eprintln!("[wifi] BSS transition: the disassociation timer ran out"); }
            self.leave(10, REASON_PREV_AUTH_NOT_VALID, now_us);
        }
        if self.wpa.state == WpaState::AwaitingMessage2 && self.eapol_retry_at.is_some_and(|t| now_us >= t) {
            if self.eapol_tries < EAPOL_TRIES {
                self.wpa.replay += 1;
                let m1 = self.eapol(0x008a | self.key_version(), self.wpa.anonce, &[], None);
                self.send(now_us, m1);
                self.eapol_tries += 1;
                self.eapol_retry_at = Some(now_us + EAPOL_TIMEOUT_US);
            } else {
                if self.log { eprintln!("[wifi] WPA2: no valid message 2 after {} tries of message 1: deauthenticated, reason 15", self.eapol_tries); }
                self.deauth(REASON_4WAY_HANDSHAKE_TIMEOUT, now_us);
            }
        }
        if self.wpa.rekey.is_some_and(|(_, _, t)| now_us >= t) { self.group_key_message(now_us); }
        // a management exchange goes first; data held for a dozing station must not hold up the beacon
        // whose TIM announces them
        let mgmt_pending = self.queue.iter().any(|a| a.frame[0] & 0x0c == 0 && !is_beacon(&a.frame));
        if now_us >= self.next_beacon_us && !mgmt_pending {
            self.next_beacon_us += self.beacon_interval_us;
            if self.next_beacon_us <= now_us { self.next_beacon_us = now_us + self.beacon_interval_us; }
            let b = self.beacon_like(8, &[0xff; 6], now_us); self.stats.0 += 1;
            if self.dtim_count == 0 { self.dtim_sent = true; }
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
                    self.forget_station();
                    self.sta = a2; self.state = StaState::Authenticated; self.wpa.ft = None;
                    let mut r = self.hdr(11 << 4, &a2, &self.cfg.bssid.clone());
                    r.extend_from_slice(&[0, 0, 2, 0, 0, 0]);                                // open, seq 2, status success
                    self.send(now_us + 300, r);
                } else if alg == 2 && seq == 1 && self.ft() {
                    self.ft_auth(f, a2, now_us);
                }
            }
            (0, 0) | (0, 2) if to_us(&f[4..10]) && self.state != StaState::Idle => {         // (re)association request
                let body = if st == 2 { 24 + 10 } else { 24 + 4 };
                let offered = ies(f, body);
                // FT: a reassociation after FT authentication carries the MIC; the keys are installed
                // without a four-way handshake (IEEE 802.11-2020 13.5.2)
                let ft_reassoc = st == 2 && self.wpa.ft.as_ref().is_some_and(|k| !k.ptk.is_empty());
                let mut ft_ies: Option<Vec<u8>> = None;
                if ft_reassoc {
                    match self.ft_check_reassoc(f, body) {
                        Ok(r) => ft_ies = Some(r),
                        Err(status) => {
                            if self.log { eprintln!("[wifi] FT: reassociation refused, status {status}; request {:02x?}", &f[24..]); }
                            let mut r = self.hdr(3 << 4, &a2, &self.cfg.bssid.clone());
                            r.extend_from_slice(&self.capability().to_le_bytes()); r.extend_from_slice(&status.to_le_bytes()); r.extend_from_slice(&0u16.to_le_bytes());
                            self.send(now_us + 300, r);
                            return None;
                        }
                    }
                }
                // the station chose FT-PSK: an initial mobility domain association
                let chose_ft = self.ft() && offered.iter().find(|(id, _)| *id == 48).and_then(|(_, d)| parse_rsne(d)).is_some_and(|r| r.akms.contains(&AKM_FT_PSK));
                self.state = StaState::Associated;
                self.sta_qos = offered.iter().any(|(id, d)| *id == 221 && d.starts_with(&[0x00, 0x50, 0xf2, 2, 0]));
                // HT capabilities: A-MPDU parameters bits 1:0 are the exponent, 2^(13 + e) - 1 bytes
                self.sta_ampdu_max = offered.iter().find(|(id, d)| *id == 45 && d.len() >= 3).filter(|_| self.sta_qos).map(|(_, d)| (1usize << (13 + (d[2] & 3))) - 1);
                // HT Capabilities Information bit 5 short GI 20; the Supported MCS Set's first
                // byte the MCS 0-7 it receives (9.4.2.55.2, 9.4.2.55.4)
                self.sta_caps = offered.iter().find(|(id, d)| *id == 45 && d.len() >= 4)
                    .map_or(rate::StaCaps::default(), |(_, d)| rate::StaCaps { ht: true, mcs_mask: d[3], sgi20: d[0] & 0x20 != 0, ..Default::default() });
                self.sta_caps.band5 = band5(self.cfg.channel);
                // HE Capabilities (extension 35): the Rx HE-MCS map for one stream, bits 1:0 of
                // the first map after the MAC (6) and PHY (11) capabilities: 0 MCS 0-7, 1 0-9,
                // 2 0-11, 3 none (9.4.2.248.4); used when this access point does HE
                if self.cfg.profile.he {
                    self.sta_caps.he_mcs_max = offered.iter().find(|(id, d)| *id == 255 && d.len() >= 20 && d[0] == 35)
                        .and_then(|(_, d)| match d[18] & 3 { 0 => Some(7), 1 => Some(9), 2 => Some(11), _ => None });
                }
                self.ba = BaState::None;
                // a reassociation request is answered with a reassociation response
                let mut r = self.hdr(if st == 2 { 3 << 4 } else { 1 << 4 }, &a2, &self.cfg.bssid.clone());
                r.extend_from_slice(&self.capability().to_le_bytes()); r.extend_from_slice(&[0, 0]); r.extend_from_slice(&(0xc000 | self.aid).to_le_bytes());
                self.rate_ies(&mut r, false); self.rate_ies(&mut r, true);
                if let Some(ies) = &ft_ies {
                    r.extend_from_slice(ies);
                } else if chose_ft {
                    // initial mobility domain association: MDE and an FTE with the key holders
                    // (hostapd `wpa_sm_write_assoc_resp_ies` for open authentication)
                    let (sta, bssid, pmk, ssid, r0kh) = (a2, self.cfg.bssid, self.wpa.pmk, self.cfg.ssid.clone(), self.r0kh_id());
                    self.wpa.ft = Some(ft_keys(&pmk, ssid.as_bytes(), &r0kh, &bssid, &sta));
                    r.extend_from_slice(&self.mde());
                    r.extend_from_slice(&fte(0, None, None, &bssid, &r0kh, &[]));
                } else { self.wpa.ft = None; }
                self.ht_ies(&mut r);
                self.send(now_us + 300, r);
                if ft_ies.is_some() {
                    // the keys are in place: no four-way handshake
                    self.wpa.state = WpaState::Installed;
                    if self.log { eprintln!("[wifi] FT: reassociated, keys installed"); }
                } else if self.cfg.psk.is_some() {                       // WPA2: start the four-way handshake
                    self.wpa.replay += 1;
                    let m1 = self.eapol(0x008a | self.key_version(), self.wpa.anonce, &[], None);
                    self.send(now_us + 30_000, m1);
                    self.wpa.state = WpaState::AwaitingMessage2;
                    self.eapol_tries = 1;
                    self.eapol_retry_at = Some(now_us + 30_000 + EAPOL_FIRST_TIMEOUT_US);
                }
            }
            (0, 12) | (0, 10) if to_us(&f[4..10]) => self.forget_station(),
            (0, 13) if to_us(&f[4..10]) && f.len() >= 27 && f[24] == 3 => self.on_block_ack_action(f, now_us),
            // a BSS Transition Management Query (WNM action 6): hostapd answers with a request of the
            // same dialog token, request mode 0, no candidates, validity 1 (wnm_ap.c
            // `ieee802_11_send_bss_trans_mgmt_request`)
            (0, 13) if to_us(&f[4..10]) && f.len() >= 28 && f[24] == 10 && f[25] == 6 && self.cfg.profile.roaming => {
                let (sta, bssid) = (a2, self.cfg.bssid);
                let mut r = self.hdr(13 << 4, &sta, &bssid);
                r.extend_from_slice(&[10, 7, f[26], 0, 0, 0, 1]);
                self.send(now_us + 200, r);
            }
            // a BSS Transition Management Response (WNM action 8): its status (0 accept)
            (0, 13) if to_us(&f[4..10]) && f.len() >= 28 && f[24] == 10 && f[25] == 8 => {
                self.btm_status = Some(f[27]);
                if self.log { eprintln!("[wifi] BSS transition response: status {}", f[27]); }
            }
            (2, _) if self.state == StaState::Associated && f[4..10] == self.cfg.bssid => {  // data to the DS
                if st == 4 || st == 12 { return None; }                                       // null frames (power save)
                let hdr = data_header_len(fc);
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
            let m = self.eapol_mic(kck, &body);
            body[mic_at..mic_at + 16].copy_from_slice(&m);
        }
        let sta = self.sta; let bssid = self.cfg.bssid;
        // once the keys are in place EAPOL travels under them too (12.6.21)
        let protected = self.wpa.state == WpaState::Installed;
        let mut f = self.hdr(0x0208 | if protected { 0x4000 } else { 0 }, &sta, &bssid);   // data, from-DS
        f[16..22].copy_from_slice(&bssid);
        if protected { self.ccmp_header(&mut f, 0); }
        f.extend_from_slice(&[0xaa, 0xaa, 0x03, 0, 0, 0, 0x88, 0x8e]);
        f.extend_from_slice(&body);
        if protected { f.extend_from_slice(&[0u8; 8]); }                   // MIC space
        f
    }
    /// A CCMP header with the next packet number, as the hardware leaves it after decrypting in place.
    fn ccmp_header(&mut self, f: &mut Vec<u8>, key_id: u8) {
        self.pn += 1;
        let pn = self.pn;
        f.extend_from_slice(&[pn as u8, (pn >> 8) as u8, 0, 0x20 | key_id << 6, (pn >> 16) as u8, (pn >> 24) as u8, (pn >> 32) as u8, (pn >> 40) as u8]);
    }

    /// Give the station a new group key (IEEE 802.11-2020 12.7.7; hostapd `wpa_group_rekey`, which
    /// it does every `wpa_group_rekey` seconds, a day by default with CCMP): message 1 under the
    /// pairwise key, again on the four-way handshake's timers until message 2 comes.
    pub fn rekey_group(&mut self, now_us: u64) -> Result<(), &'static str> {
        if self.wpa.state != WpaState::Installed || self.wpa.kck_kek.is_none() { return Err("no station with keys"); }
        let seed = esp_periph::crypto::sha1(&[&self.wpa.gtk[..], &self.wpa.replay.to_be_bytes(), b"rekey"].concat());
        let mut gtk = [0u8; 16]; gtk.copy_from_slice(&seed[..16]);
        self.wpa.rekey = Some((gtk, 0, now_us));
        self.group_key_message(now_us);
        Ok(())
    }
    fn group_key_message(&mut self, now_us: u64) {
        // the station left meanwhile
        if self.state != StaState::Associated { self.wpa.rekey = None; }
        let (Some((gtk, tries, _)), Some(keys)) = (self.wpa.rekey, self.wpa.kck_kek) else { return };
        if tries >= EAPOL_TRIES {
            if self.log { eprintln!("[wifi] group key: no message 2 after {tries} tries of message 1: deauthenticated, reason 16"); }
            return self.deauth(REASON_GROUP_KEY_TIMEOUT, now_us);
        }
        self.wpa.rekey = Some((gtk, tries + 1, now_us + if tries == 0 { EAPOL_FIRST_TIMEOUT_US } else { EAPOL_TIMEOUT_US }));
        let mut kd = Self::gtk_kde(3 - self.wpa.gtk_id, &gtk);
        pad_key_data(&mut kd);
        let mut kek = [0u8; 16]; kek.copy_from_slice(&keys[16..]);
        self.wpa.replay += 1;
        let nonce = esp_periph::crypto::sha256(&[&gtk[..], b"GNonce"].concat());
        // pairwise bit clear: a group key; secure, MIC, ACK, encrypted key data
        let m = self.eapol(0x1380 | self.key_version(), nonce, &esp_periph::crypto::aes_key_wrap(&kek, &kd), Some(&keys[..16]));
        self.send(now_us, m);
    }
    /// The GTK KDE (12.7.2): key ID and key.
    fn gtk_kde(id: u8, gtk: &[u8; 16]) -> Vec<u8> {
        let mut k = vec![0xdd, 22, 0x00, 0x0f, 0xac, 0x01, id, 0x00];
        k.extend_from_slice(gtk);
        k
    }
    /// Whether the MIC of the station's EAPOL-Key frame `body` verifies under `kck`.
    fn mic_verifies(&self, kck: &[u8], body: &[u8]) -> bool {
        let mut zeroed = body.to_vec();
        zeroed[81..97].fill(0);
        self.eapol_mic(kck, &zeroed)[..] == body[81..97]
    }

    /// Key descriptor version: 2 (HMAC-SHA1 MIC, AES key wrap) for PSK, 3 (AES-128-CMAC) for
    /// FT-PSK (IEEE 802.11-2020 12.7.2).
    fn key_version(&self) -> u16 { if self.wpa.ft.is_some() { 3 } else { 2 } }
    fn eapol_mic(&self, kck: &[u8], body: &[u8]) -> [u8; 16] {
        let mut m = [0u8; 16];
        if self.wpa.ft.is_some() { let mut k = [0u8; 16]; k.copy_from_slice(&kck[..16]); m = esp_periph::crypto::aes128_cmac(&k, body); }
        else { m.copy_from_slice(&esp_periph::crypto::hmac_sha1(kck, body)[..16]); }
        m
    }

    /// FT authentication request (algorithm 2, IEEE 802.11-2020 13.5.2; hostapd
    /// `wpa_ft_process_auth_req` with `ft_psk_generate_local`): the RSNE names PMKR0Name, the
    /// FTE carries the SNonce and the R0KH-ID the station's keys came from. This access point
    /// derives PMK-R0 from the passphrase with that R0KH-ID, checks the name, derives its own
    /// PMK-R1 and the PTK, and answers with its ANonce.
    fn ft_auth(&mut self, f: &[u8], sta: [u8; 6], now_us: u64) {
        let offered = ies(f, 30);
        let rsne = offered.iter().find(|(id, _)| *id == 48).and_then(|(_, d)| parse_rsne(d));
        let mde_ok = offered.iter().any(|(id, d)| *id == 54 && d.len() == 3 && d[..2] == MOBILITY_DOMAIN);
        let ftd = offered.iter().find(|(id, d)| *id == 55 && d.len() >= 82).map(|(_, d)| d.to_vec());
        let status = |s: &mut Self, code: u16, body: &[u8]| {
            let bssid = s.cfg.bssid;
            let mut r = s.hdr(11 << 4, &sta, &bssid);
            r.extend_from_slice(&2u16.to_le_bytes()); r.extend_from_slice(&2u16.to_le_bytes()); r.extend_from_slice(&code.to_le_bytes());
            r.extend_from_slice(body);
            s.send(now_us + 300, r);
        };
        if !mde_ok { return status(self, STATUS_INVALID_MDE, &[]); }
        let (Some(rsne), Some(ftd)) = (rsne, ftd) else { return status(self, STATUS_INVALID_FTE, &[]) };
        let Some(pmkr0) = rsne.pmkids.first().copied() else { return status(self, STATUS_INVALID_PMKID, &[]) };
        let mut snonce = [0u8; 32]; snonce.copy_from_slice(&ftd[50..82]);
        let r0kh = ies(&ftd, 82).into_iter().find(|(id, _)| *id == 3).map(|(_, d)| d);
        let Some(r0kh) = r0kh else { return status(self, STATUS_INVALID_FTE, &[]) };
        let (bssid, pmk, ssid) = (self.cfg.bssid, self.wpa.pmk, self.cfg.ssid.clone());
        let mut keys = ft_keys(&pmk, ssid.as_bytes(), &r0kh, &bssid, &sta);
        if keys.pmk_r0_name != pmkr0 {
            if self.log { eprintln!("[wifi] FT: PMKR0Name {:02x?} not ours ({:02x?})", &pmkr0[..4], &keys.pmk_r0_name[..4]); }
            return status(self, STATUS_INVALID_PMKID, &[]);
        }
        // a fresh ANonce, deterministic like the others
        let an = esp_periph::crypto::sha256(&[&self.wpa.anonce[..], &sta[..], b"FT"].concat());
        self.wpa.anonce = an;
        keys.snonce = snonce;
        keys.ptk = ft_ptk(&keys.pmk_r1, &snonce, &an, &bssid, &sta);
        self.forget_station();
        self.sta = sta; self.state = StaState::Authenticated;
        let mut body = self.rsn_ie(Some(&pmkr0));
        body.extend_from_slice(&self.mde());
        body.extend_from_slice(&fte(0, Some(&an), Some(&snonce), &bssid, &r0kh, &[]));
        self.wpa.tk = keys.ptk[32..48].try_into().ok();
        self.wpa.kck_kek = keys.ptk[..32].try_into().ok();
        self.wpa.rekey = None;
        self.wpa.ft = Some(keys);
        if self.log { eprintln!("[wifi] FT: authentication from {}, PMKR0Name matches", mac_str(&sta)); }
        status(self, 0, &body);
    }

    /// Check a reassociation request after FT authentication (hostapd `wpa_ft_validate_reassoc`):
    /// the RSNE names PMKR1Name, the nonces are ours and the MIC (sequence 5) verifies. Returns
    /// the RSNE, MDE and FTE of the reassociation response, its MIC (sequence 6) over them and
    /// the group key wrapped with the KEK in the FTE (hostapd `wpa_ft_gtk_subelem`).
    fn ft_check_reassoc(&mut self, f: &[u8], body: usize) -> Result<Vec<u8>, u16> {
        let keys = self.wpa.ft.clone().ok_or(STATUS_INVALID_FTE)?;
        // the last of each element counts, as hostapd's parsers keep it: ESP-IDF's station sends its
        // plain RSNE first and appends the FT one (with PMKR1Name) that the MIC covers
        let raw = |id: u8| -> Option<Vec<u8>> {
            let (mut p, mut found) = (body, None);
            while p + 2 <= f.len() { let l = f[p + 1] as usize; if p + 2 + l > f.len() { break; } if f[p] == id { found = Some(f[p..p + 2 + l].to_vec()); } p += 2 + l; }
            found
        };
        let (rsne, mde, fte_req) = (raw(48).ok_or(STATUS_INVALID_PMKID)?, raw(54).ok_or(STATUS_INVALID_MDE)?, raw(55).ok_or(STATUS_INVALID_FTE)?);
        let parsed = parse_rsne(&rsne[2..]).ok_or(STATUS_INVALID_PMKID)?;
        if parsed.pmkids.first() != Some(&keys.pmk_r1_name) { return Err(STATUS_INVALID_PMKID); }
        if fte_req.len() < 86 || fte_req[3] != 3 || fte_req[20..52] != self.wpa.anonce || fte_req[52..84] != keys.snonce { return Err(STATUS_INVALID_FTE); }
        let (sta, bssid) = (self.sta, self.cfg.bssid);
        let mic = ft_mic(&keys.ptk[..16], &sta, &bssid, 5, &rsne, &mde, &fte_req);
        if mic[..] != fte_req[4..20] {
            if self.log { eprintln!("[wifi] FT: reassociation MIC does not verify"); }
            return Err(STATUS_INVALID_FTE);
        }
        // the GTK subelement: key info (key ID 1), key length, RSC, the key wrapped with the KEK
        let mut kek = [0u8; 16]; kek.copy_from_slice(&keys.ptk[16..32]);
        let wrapped = esp_periph::crypto::aes_key_wrap(&kek, &self.wpa.gtk);
        let mut gtk = vec![2, (11 + wrapped.len()) as u8, self.wpa.gtk_id, 0, 16];
        gtk.extend_from_slice(&[0; 8]); gtk.extend_from_slice(&wrapped);
        let anonce = self.wpa.anonce;
        let rsne_resp = self.rsn_ie(Some(&keys.pmk_r1_name));
        let mde_resp = self.mde();
        let mut fte_resp = fte(3, Some(&anonce), Some(&keys.snonce), &bssid, &keys.r0kh_id, &gtk);
        let mic = ft_mic(&keys.ptk[..16], &sta, &bssid, 6, &rsne_resp, &mde_resp, &fte_resp);
        fte_resp[4..20].copy_from_slice(&mic);
        Ok([rsne_resp, mde_resp, fte_resp].concat())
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
            let ptk = match &mut self.wpa.ft {
                Some(k) => { k.snonce = snonce; let p = ft_ptk(&k.pmk_r1, &snonce, &an, &aa, &spa); k.ptk = p.clone(); p }
                None => esp_periph::crypto::prf(&self.wpa.pmk, "Pairwise key expansion", &data, 384),
            };
            // a MIC that does not verify means another passphrase: hostapd drops the message
            // ("invalid MIC in msg 2/4") and message 1 goes again on its timer
            let ok = self.mic_verifies(&ptk[..16], body);
            if self.log { eprintln!("[wifi] WPA2 msg2: PTK derived, station MIC {}", if ok { "VERIFIED" } else { "MISMATCH" }); }
            if !ok { self.mic_failures += 1; return; }
            self.eapol_retry_at = None;
            self.wpa.tk = ptk[32..48].try_into().ok();
            self.wpa.kck_kek = ptk[..32].try_into().ok();
            self.wpa.rekey = None;

            // message 3: RSN IE + the group key, wrapped with the KEK
            let mut kd = Vec::new();
            let ft = self.wpa.ft.clone();
            match &ft {
                // FT: the RSNE names PMKR1Name and is followed by the MDE (hostapd's `wpa_ie`)
                Some(k) => { kd.extend_from_slice(&self.rsn_ie(Some(&k.pmk_r1_name))); kd.extend_from_slice(&self.mde()); }
                None => kd.extend_from_slice(RSN_IE),
            }
            kd.extend_from_slice(&Self::gtk_kde(self.wpa.gtk_id, &self.wpa.gtk));
            if let Some(k) = &ft {
                // the association response's FTE, the reassociation deadline (TIE type 1, TU) and the
                // key lifetime (type 2, s) (hostapd `wpa_send_eapol` message 3 for FT)
                kd.extend_from_slice(&fte(0, None, None, &self.cfg.bssid.clone(), &k.r0kh_id, &[]));
                kd.extend_from_slice(&[56, 5, 1]); kd.extend_from_slice(&FT_REASSOC_DEADLINE_TU.to_le_bytes());
                kd.extend_from_slice(&[56, 5, 2]); kd.extend_from_slice(&FT_R0_KEY_LIFETIME_S.to_le_bytes());
            }
            pad_key_data(&mut kd);
            let mut kek = [0u8; 16]; kek.copy_from_slice(&ptk[16..32]);
            let wrapped = esp_periph::crypto::aes_key_wrap(&kek, &kd);
            self.wpa.replay += 1;
            let anonce = self.wpa.anonce;
            let m3 = self.eapol(0x13c8 | self.key_version(), anonce, &wrapped, Some(&ptk[..16]));
            self.send(now_us + 2_000, m3);
            self.wpa.state = WpaState::AwaitingMessage4;
        } else if secure && matches!(self.wpa.state, WpaState::AwaitingMessage4 | WpaState::Installed) {
            let Some(keys) = self.wpa.kck_kek else { return };
            if !self.mic_verifies(&keys[..16], body) {
                self.mic_failures += 1;
                if self.log { eprintln!("[wifi] EAPOL-Key frame with a wrong MIC dropped"); }
                return;
            }
            if self.wpa.state == WpaState::Installed {
                // message 2 of the group key handshake (key type 0): the new key is in use from now on
                if let (0, Some((gtk, _, _))) = (key_info & 0x0008, self.wpa.rekey) {
                    self.wpa.gtk = gtk;
                    self.wpa.gtk_id = 3 - self.wpa.gtk_id;
                    self.wpa.rekey = None;
                    if self.log { eprintln!("[wifi] group key {} in use", self.wpa.gtk_id); }
                }
                return;
            }
            self.wpa.state = WpaState::Installed;
            if self.log { eprintln!("[wifi] WPA2 four-way handshake complete"); }
        }
    }

    /// The key a protected frame is encrypted under on the air: the group key for a group address,
    /// else the pairwise one.
    pub fn air_key(&self, frame: &[u8]) -> Option<&[u8; 16]> {
        if frame.len() > 4 && frame[4] & 1 != 0 { Some(&self.wpa.gtk) } else { self.wpa.tk.as_ref() }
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
            let keyid = if dst[0] & 1 != 0 { self.wpa.gtk_id } else { 0 };                       // group frames use the GTK
            self.ccmp_header(&mut f, keyid);
        }
        f.extend_from_slice(&[0xaa, 0xaa, 0x03, 0, 0, 0]); f.extend_from_slice(&eth[12..14]);  // LLC/SNAP
        f.extend_from_slice(&eth[14..]);
        if ccmp_hdr { f.extend_from_slice(&[0u8; 8]); }                                         // MIC space
        Some(f)
    }
}

/// 802.11 data frame (to the DS) -> Ethernet frame.
/// The MAC header length of a data frame (without address 4): 24, 26 with QoS Control, and 4 more
/// with an HT Control field, which a QoS data frame carries when its Order bit is set
/// (IEEE 802.11-2020 9.2.4.1.10; an HE station sends its A-Control there to an access point that
/// offers +HTC-HE).
pub fn data_header_len(fc: u16) -> usize {
    let qos = (fc >> 4) & 8 != 0;
    if !qos { 24 } else if fc & 0x8000 != 0 { 30 } else { 26 }
}

/// A MAC that inserts the HT Control field itself (the C5's, MAC version 3): the frame in the
/// transmit descriptor has the Order bit set but no HT Control, its CCMP header right after QoS
/// Control (read off the QoS data ESP-IDF v5.5's library queues to an HE access point). The
/// field goes in after QoS Control as the hardware would put it; its content, the library's
/// A-Control, is not decoded: an HE variant with nothing in it (**guess**).
pub fn insert_ht_control(frame: &mut Vec<u8>) {
    let qos_data = frame.len() >= 26 && frame[0] & 0x0c == 0x08 && frame[0] & 0x80 != 0;
    if qos_data && frame[1] & 0x80 != 0 && frame[1] & 0x03 != 0x03 { frame.splice(26..26, [0x03, 0, 0, 0]); }
}

pub fn data_to_eth(f: &[u8]) -> Option<Vec<u8>> {
    if f.len() < 2 { return None; }
    let fc = u16::from_le_bytes([f[0], f[1]]);
    let hdr = data_header_len(fc);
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
