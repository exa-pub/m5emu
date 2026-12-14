//! The station's link to the access point, behind the [`Air`] seam.

use super::phy::{ack_us, aifs_us, airtime_us, SLOT_US};
use super::{data_to_eth, is_beacon, AirFrame, ApConfig, VirtualAp};
use crate::air::{Air, Phy, Ppdu, PpduId, RxMeta, RxView, TxOutcome, TxVector};
use crate::clock::SplitMix64;
use crate::net::{nat::Nat, VirtualNet};

/// The station's side of the air, the same behind every chip's MAC: the access point it hears, the
/// network behind that access point (or the host's Ethernet relay instead), the pacing of received
/// frames and the counts for the end-of-run report. Each chip's bus moves frames between this and
/// its own descriptors through [`Air`]; the descriptor and receive-header layouts are the chip's.
/// The bus attaches the access point and network through `SocBus::attach_wifi`, which also
/// refreshes the chip's own scheduling of WiFi work.
#[derive(Default)]
pub struct Station {
    ap: Option<VirtualAp>,
    net: Option<VirtualNet>,
    /// the host relays raw Ethernet (`set_ethernet_relay`) instead of the virtual network answering
    relay: bool,
    /// the world's seed and epoch, for the network behind the access point
    clock: crate::Clock,
    /// Ethernet frames the station sent, for the network or the relay
    eth_tx: Vec<Vec<u8>>,
    /// Ethernet frames for the station, from the network or the relay
    eth_rx: Vec<Vec<u8>>,
    /// when the last frame for the station ended
    last_rx_us: u64,
    /// the access point's PPDU on the air (or waiting for the medium), delivered at its end
    on_air: Option<OnAir>,
    /// when the medium is idle again: the end of the last exchange, its ACK included
    medium_free_us: u64,
    /// the access point's and the station's backoff draws
    ap_backoff: SplitMix64,
    sta_backoff: SplitMix64,
    /// when the network last read the host's sockets
    net_polled_us: u64,
    /// the last PPDU handed out
    next_id: PpduId,
    /// frames the station sent and received
    tx_frames: u64,
    rx_frames: u64,
    /// received frames with no usable descriptor
    rx_dropped: u64,
    /// relayed frames that were too long or found the relay queue full
    tx_dropped: u64,
}

/// The lowest basic rate this access point advertises: 1 Mbit/s DSSS, long preamble.
const LOWEST_BASIC: Phy = Phy::Dsss { rate_100kbps: 10, short_preamble: false };

/// A receive descriptor's `has_data` bit (word 0 bit 30), the same on the S3, C3 and C6 MACs: the
/// hardware filled it and software has not recycled it yet.
pub const RX_DESC_HAS_DATA: u32 = 1 << 30;
/// The longest Ethernet frame the relay takes or gives, without FCS, and the relay queues' depth.
const RELAY_FRAME_MAX: usize = 1518;
const RELAY_QUEUE: usize = 64;
/// The noise floor in a 20 MHz channel: -174 dBm/Hz thermal noise + 10 log10(20 MHz) = -101 dBm,
/// plus a receiver noise figure of 7 dB (**guess**, docs/world.md "Radio medium").
pub const NOISE_FLOOR_DBM: i8 = -94;
/// EDCA best effort, AIFSN and CWmin, of an access point (hostapd.conf `tx_queue_data2_*`:
/// aifs 3, cwmin 15) and of a station (`wmm_ac_be_*`: aifs 3, cwmin 15). Retries do not double
/// CW yet: every exchange draws from [0, CWmin].
const AP_AIFSN: u64 = 3;
const STA_AIFSN: u64 = 3;
const CW_MIN: u64 = 15;

/// A PPDU of the access point's, from the moment it is chosen until its end.
#[derive(Clone, Debug)]
struct OnAir { id: PpduId, frame: Vec<u8>, phy: Phy, end_us: u64 }
/// How long the air waits for software to recycle the last descriptor before it delivers anyway.
const RX_STALL_US: u64 = 50_000;
/// Frames from the station are handled the moment they are sent, but reading the host sockets
/// means syscalls: doing that every scheduling round costs more than emulating the CPU. This is
/// well under any timeout the guest's TCP stack cares about.
const NET_POLL_US: u64 = 500;

impl Station {
    /// Put an access point and the network behind it on the air, replacing any there were. The
    /// queues, pacing and counts start again; the relay mode and the world's clock stay.
    pub fn attach(&mut self, ap: Option<VirtualAp>, mut net: Option<VirtualNet>) {
        if let Some(n) = &mut net { n.clock = self.clock; }
        *self = Station { ap, net, relay: self.relay, clock: self.clock, ..Default::default() };
        self.seed_draws();
    }
    /// The world's seed and epoch: NTP answers from this epoch, and the backoff draws come from
    /// this seed.
    pub fn set_clock(&mut self, clock: crate::Clock) {
        self.clock = clock;
        if let Some(n) = &mut self.net { n.clock = clock; }
        self.seed_draws();
    }
    fn seed_draws(&mut self) {
        self.ap_backoff = self.clock.stream(1, "ap-backoff");
        self.sta_backoff = self.clock.stream(2, "sta-backoff");
    }
    /// `attach` with a fresh access point for `cfg` and network, `nat` to the host if given;
    /// `log_frames` prints the access point's frames, `log_net` what the network answers.
    pub fn attach_new(&mut self, cfg: ApConfig, nat: Option<Nat>, log_frames: bool, log_net: bool) {
        let mut net = VirtualNet::new(log_net);
        net.nat = nat;
        self.attach(Some(VirtualAp::new(cfg, log_frames)), Some(net));
    }
    /// What a guest reboot keeps: the host's access point, network and relay mode. The queues, the
    /// pacing and the counts start again.
    pub fn surviving_reboot(self) -> Self {
        let mut s = Station { ap: self.ap, net: self.net, relay: self.relay, clock: self.clock, ..Default::default() };
        s.seed_draws();
        s
    }

    pub fn ap(&self) -> Option<&VirtualAp> { self.ap.as_ref() }
    pub fn ap_mut(&mut self) -> Option<&mut VirtualAp> { self.ap.as_mut() }
    #[inline]
    pub fn has_ap(&self) -> bool { self.ap.is_some() }
    /// Whether the access point prints its frames (`--debug wifi-frames`); the adapters print what
    /// they deliver then too.
    pub fn logs_frames(&self) -> bool { self.ap.as_ref().is_some_and(|ap| ap.log) }
    #[inline]
    pub fn net(&self) -> Option<&VirtualNet> { self.net.as_ref() }
    pub fn net_mut(&mut self) -> Option<&mut VirtualNet> { self.net.as_mut() }
    pub fn relay(&self) -> bool { self.relay }
    /// Ethernet frames the station sent that the network or the relay has not taken yet.
    pub fn eth_tx_pending(&self) -> usize { self.eth_tx.len() }
    pub fn tx_frames(&self) -> u64 { self.tx_frames }
    pub fn rx_frames(&self) -> u64 { self.rx_frames }
    pub fn rx_dropped(&self) -> u64 { self.rx_dropped }
    pub fn tx_dropped(&self) -> u64 { self.tx_dropped }

    /// The PHY the access point sends `frame` (without FCS) with. Management frames, group frames
    /// and EAPOL go at the lowest basic rate, as mac80211 does (`rate_control_send_low`: frames that
    /// are not data or need no ACK; `IEEE80211_TX_CTL_USE_MINRATE` for the control port); unicast
    /// data at the link's rate.
    fn ap_phy(&self, frame: &[u8]) -> Phy {
        let data = frame.len() >= 24 && frame[0] & 0x0c == 0x08;
        let group = frame.len() >= 5 && frame[4] & 1 != 0;
        let eapol = data && frame.windows(8).take(48).any(|w| w == [0xaa, 0xaa, 0x03, 0, 0, 0, 0x88, 0x8e]);
        match &self.ap { Some(ap) if data && !group && !eapol => ap.cfg.rate, _ => LOWEST_BASIC }
    }
    /// A backoff of [0, CWmin] slots.
    fn backoff_us(rng: &mut SplitMix64) -> u64 { rng.below(CW_MIN + 1) * SLOT_US }

    /// The next frame for the station's receive ring, if one is due: the access point's beacons
    /// and responses, then what the network sends. `ring_busy` says the ring cannot take a frame
    /// now. The S3's library was seen to indicate a frame up the 802.11 stack only while the
    /// descriptor ring is shallow: with several filled descriptors pending it switches to batch
    /// block-recycle and drops them. So on the S3 (and the C3 and C6, paced the same way; their
    /// station goldens pass with it, but it was not measured on their silicon) the adapter calls
    /// the ring busy until software has recycled the last descriptor, which is what a real radio
    /// sees at low traffic. The air waits, but not for ever: after `RX_STALL_US` the frame goes
    /// anyway, as a real ring would overflow. Management responses (auth, assoc, probe) go before
    /// beacons, so a connect exchange is not crowded out by beacon traffic; the rest waits in the
    /// access point's queue.
    fn next_rx(&mut self, now_us: u64, ring_busy: bool) -> Option<Vec<u8>> {
        if now_us < self.medium_free_us { return None; }
        if ring_busy && now_us.wrapping_sub(self.last_rx_us) < RX_STALL_US { return None; }
        let ap = self.ap.as_mut()?;
        let mut due = ap.step(now_us);
        let eth_in = if self.relay {
            if due.is_empty() && !self.eth_rx.is_empty() { vec![self.eth_rx.remove(0)] } else { Vec::new() }
        } else { std::mem::take(&mut self.eth_rx) };
        for e in eth_in { if let Some(f) = ap.data_from_ds(&e) { due.push(AirFrame { at_us: now_us, frame: f }); } }
        if due.is_empty() { return None; }
        due.sort_by_key(|a| (is_beacon(&a.frame), a.at_us));
        let first = due.remove(0);
        ap.queue.extend(due);
        Some(first.frame)
    }

    /// Put the next frame on the air if one is due and the medium lets it: it starts after AIFS
    /// and a backoff once the medium is idle, and is delivered at its end.
    fn schedule(&mut self, now_us: u64, ring_busy: bool) {
        if self.on_air.is_some() { return; }
        let Some(frame) = self.next_rx(now_us, ring_busy) else { return };
        let phy = self.ap_phy(&frame);
        let start = now_us.max(self.medium_free_us + aifs_us(AP_AIFSN) + Self::backoff_us(&mut self.ap_backoff));
        let end_us = start + airtime_us(phy, frame.len() + 4);
        let unicast = frame.len() >= 5 && frame[4] & 1 == 0;
        // the medium carries the frame and the station's ACK
        self.medium_free_us = end_us + if unicast { ack_us(phy) } else { 0 };
        self.next_id += 1;
        self.on_air = Some(OnAir { id: self.next_id, frame, phy, end_us });
    }

    /// Switch the host's Ethernet relay on or off; a change empties both queues.
    pub fn set_relay(&mut self, enabled: bool) {
        if self.relay != enabled { self.eth_tx.clear(); self.eth_rx.clear(); self.relay = enabled; }
    }

    /// The frames the station sent since the last call, in relay mode.
    pub fn take_relay_frames(&mut self) -> Vec<Vec<u8>> {
        if self.relay { std::mem::take(&mut self.eth_tx) } else { Vec::new() }
    }

    /// A frame from the host for the station, in relay mode.
    pub fn receive_relay_frame(&mut self, frame: &[u8]) -> Result<(), String> {
        if !self.relay || self.ap.is_none() { return Err("Ethernet relay requires relay mode and a virtual AP".into()); }
        if !(14..=RELAY_FRAME_MAX).contains(&frame.len()) { return Err(format!("Ethernet frame must be 14..={RELAY_FRAME_MAX} bytes without FCS")); }
        if self.eth_rx.len() >= RELAY_QUEUE { return Err("Ethernet receive queue full".into()); }
        self.eth_rx.push(frame.to_vec());
        Ok(())
    }

    /// The access point and its network for the host UI: the members of a JSON object, without
    /// the braces (`SocBus::wifi_state`).
    pub fn host_state(&self) -> String {
        let report = self.report();
        match self.ap() {
            Some(ap) => format!("\"ssid\":\"{}\",\"channel\":{},\"secured\":{},\"internet\":{},\"report\":\"{}\"", crate::json_escape(&ap.cfg.ssid), ap.cfg.channel, ap.cfg.psk.is_some(),
                                self.net().is_some(), crate::json_escape(&report)),
            None => "\"ssid\":null".to_string(),
        }
    }
    /// The end-of-run lines, one per line without a final newline: what the station sent and
    /// received, what the access point saw, and what the network behind it answered. Empty when
    /// the station never used the radio and there is no network.
    pub fn report(&self) -> String {
        let mut lines = Vec::new();
        if self.tx_frames + self.rx_frames > 0 { lines.push(format!("[emu] wifi: {} frames sent by the station, {} received ({} dropped: no descriptor){}", self.tx_frames, self.rx_frames, self.rx_dropped, self.ap.as_ref().map_or(String::new(), |ap| format!("; AP: {} beacons, {} probe responses, {} data frames from the station, state {:?}", ap.stats.0, ap.stats.1, ap.stats.2, ap.state)))); }
        if let Some(n) = &self.net { lines.push(format!("[emu] net: {} DHCP leases, {} ARP replies, {} DNS answers, {} NTP answers, {} TCP refused, {} pings, {} frames ignored", n.dhcp_acks, n.arp_replies, n.dns_answers, n.ntp_answers, n.tcp_rejects, n.pings, n.unhandled));
            if let Some(t) = &n.nat { lines.push(format!("[emu] nat: {} TCP connections ({} failed), {} UDP flows ({} evicted, {} send errors), {} bytes out, {} bytes in", t.tcp_opened, t.tcp_refused, t.udp_flows, t.udp_evicted, t.udp_send_errors, t.bytes_to_host, t.bytes_to_guest)); } }
        lines.join("\n")
    }
}

impl Air for Station {
    /// The end of the PPDU on the air; else, once the medium is idle, whatever the access point
    /// has queued and the network has sent, and otherwise the next beacon; and the network's next
    /// poll of the host.
    #[inline]
    fn next_event_us(&self) -> Option<u64> {
        let net = match &self.net {
            Some(_) if !self.relay => Some(if self.eth_tx.is_empty() { self.net_polled_us + NET_POLL_US } else { 0 }),
            _ => None,
        };
        let rx = match (&self.on_air, &self.ap) {
            (Some(p), _) => Some(p.end_us),
            (None, Some(ap)) => Some(self.medium_free_us.max(if !ap.queue.is_empty() || !self.eth_rx.is_empty() { 0 } else { ap.next_beacon_us })),
            (None, None) => None,
        };
        match (rx, net) { (Some(a), Some(b)) => Some(a.min(b)), (a, b) => a.or(b) }
    }

    fn rx_due(&mut self, now_us: u64, rx: &RxView) -> Option<Ppdu> {
        self.schedule(now_us, rx.free_descriptors == 0);
        if self.on_air.as_ref().is_none_or(|p| now_us < p.end_us) { return None; }
        let p = self.on_air.take()?;
        self.last_rx_us = p.end_us;
        let (channel, rssi_dbm) = self.ap.as_ref().map_or((1, -40), |ap| (ap.cfg.channel, ap.cfg.rssi_dbm));
        // a fixed link: the configured RSSI over the noise floor
        let meta = RxMeta { rssi_dbm, noise_dbm: NOISE_FLOOR_DBM, phy: p.phy, ampdu: None, channel, secondary: 0, timestamp_us: p.end_us };
        Some(Ppdu { id: p.id, mpdus: vec![p.frame], meta })
    }

    fn rx_result(&mut self, _ppdu: PpduId, accepted: u64, _now_us: u64) {
        if accepted & 1 != 0 { self.rx_frames += 1; } else { self.rx_dropped += 1; }
    }

    /// The station's frame goes on the air once the medium is idle (after AIFS and a backoff), the
    /// access point hears it at its end and acknowledges a unicast frame; what it passes on as data
    /// goes to the network or the relay. Every frame arrives.
    fn station_tx(&mut self, frame: &[u8], tx: TxVector, now_us: u64) -> TxOutcome {
        self.tx_frames += 1;
        // which rate the PLCP words ask for is not decoded yet (step 5): taken to be the link's
        // for unicast data and the lowest basic rate for the rest (**guess**)
        let phy = tx.phy.unwrap_or_else(|| self.ap_phy(frame));
        let start = now_us.max(self.medium_free_us + aifs_us(STA_AIFSN) + Self::backoff_us(&mut self.sta_backoff));
        let end = start + airtime_us(phy, frame.len() + 4);
        let unicast = frame.len() >= 5 && frame[4] & 1 == 0;
        let done = TxOutcome { acked: true, done_at_us: end + if unicast { ack_us(phy) } else { 0 } };
        self.medium_free_us = done.done_at_us;
        let Some(ap) = &mut self.ap else { return done };
        let Some(eth) = ap.on_station_tx(frame, end).and_then(|data| data_to_eth(&data)) else { return done };
        if !self.relay || (eth.len() <= RELAY_FRAME_MAX && self.eth_tx.len() < RELAY_QUEUE) { self.eth_tx.push(eth); } else { self.tx_dropped += 1; }
        done
    }

    fn tuned(&mut self, _channel: u8, _rx_on: bool) {}

    /// The network behind the access point answers what the station sent at once and reads the
    /// host's sockets every `NET_POLL_US`. Nothing to do in relay mode: the host has the frames.
    fn advance_to(&mut self, now_us: u64) {
        if self.relay { return; }
        let Some(net) = self.net.as_mut() else { return };
        let out = std::mem::take(&mut self.eth_tx);
        let due = now_us.wrapping_sub(self.net_polled_us) >= NET_POLL_US;
        if out.is_empty() && !due { return; }
        if due { self.net_polled_us = now_us; }
        for e in out { self.eth_rx.extend(net.handle(&e, now_us)); }
        self.eth_rx.extend(net.poll(now_us));
    }
}

#[cfg(test)]
mod tests {
use super::*;
use crate::wifi::config_for_tests as config;
use crate::wifi::phy::{ack_us, aifs_us, airtime_us, SLOT_US};

const FREE: RxView = RxView { free_descriptors: 8, free_bytes: 8 * 1600 };
const BUSY: RxView = RxView { free_descriptors: 0, free_bytes: 0 };

/// `rx_due` has nothing and changes nothing before `next_event_us`.
fn nothing_due(l: &Station, t: u64) -> bool { l.next_event_us().is_none_or(|e| t < e) }

/// What `rx_due` may change: the access point's timers, queue and counts, and the link's queues,
/// pacing and medium.
fn link_state(l: &Station) -> (u64, usize, (u64, u64, u64), u16, usize, u64, u64, bool) {
    let ap = l.ap().unwrap();
    (ap.next_beacon_us, ap.queue.len(), ap.stats, ap.seq, l.eth_rx.len(), l.last_rx_us, l.medium_free_us, l.on_air.is_some())
}

#[test]
fn before_the_next_event_rx_due_delivers_and_changes_nothing() {
    for (case, relay) in [("network", false), ("relay", true)] {
        for t in (0..400_000).step_by(997) {
            // fresh, a frame queued for later, a frame from the network, and a busy medium
            for setup in 0..4 {
                let mut l = Station::default();
                l.attach(Some(VirtualAp::new(config(), false)), None);
                l.set_relay(relay);
                match setup {
                    1 => l.ap_mut().unwrap().queue.push(AirFrame { at_us: t + 1_000, frame: vec![0x40, 0, 0, 0] }),
                    2 => l.eth_rx.push(vec![0; 60]),
                    3 => { l.medium_free_us = t + 100; l.ap_mut().unwrap().queue.push(AirFrame { at_us: 0, frame: vec![0x40, 0, 0, 0] }); }
                    _ => {}
                }
                if !nothing_due(&l, t) { continue; }
                let before = link_state(&l);
                assert_eq!(l.rx_due(t, &FREE), None, "{case}, setup {setup}, t {t}: not due but a frame came");
                assert_eq!(link_state(&l), before, "{case}, setup {setup}, t {t}: not due but rx_due changed state");
            }
        }
    }
    // and it does not hide what is due: the first beacon, a queued frame, a frame from the network
    let mut l = Station::default();
    l.attach(Some(VirtualAp::new(config(), false)), None);
    let first_beacon = l.ap().unwrap().next_beacon_us;
    assert!(nothing_due(&l, first_beacon - 1) && !nothing_due(&l, first_beacon));
    l.ap_mut().unwrap().queue.push(AirFrame { at_us: 0, frame: vec![0x40, 0, 0, 0] });
    assert!(!nothing_due(&l, 1_000));
    let mut l = Station::default();
    l.attach(Some(VirtualAp::new(config(), false)), None);
    l.eth_rx.push(vec![0; 60]);
    assert!(!nothing_due(&l, 1_000));
}

/// A link with an access point and frames queued at it: `frames` are (at_us, frame type byte).
fn link_with_queue(frames: &[(u64, u8)]) -> Station {
    let mut l = Station::default();
    let mut ap = VirtualAp::new(config(), false);
    ap.next_beacon_us = u64::MAX;   // only the queued frames
    for &(at_us, fc) in frames { ap.queue.push(AirFrame { at_us, frame: vec![fc, 0, 0, 0, 0xff] }); }
    l.attach(Some(ap), None);
    l
}

/// Step the link every µs from `from` until `n` PPDUs came, taking each: (end µs, first byte).
fn drain(l: &mut Station, from: u64, n: usize, view: RxView) -> Vec<(u64, u8)> {
    let mut got = Vec::new();
    let mut t = from;
    while got.len() < n && t < from + 200_000 {
        if !nothing_due(l, t) {
            if let Some(p) = l.rx_due(t, &view) { got.push((p.meta.timestamp_us, p.mpdus[0][0])); l.rx_result(p.id, 1, t); }
        }
        t += 1;
    }
    got
}

#[test]
fn frames_take_their_airtime_and_contend_management_first() {
    // two beacons (0x80) and a probe response (0x50), all due at once
    let mut l = link_with_queue(&[(10, 0x80), (20, 0x80), (30, 0x50)]);
    let got = drain(&mut l, 1_000, 3, FREE);
    assert_eq!(got.iter().map(|g| g.1).collect::<Vec<_>>(), [0x50, 0x80, 0x80], "management first, then beacons in time order, none lost");
    // 5 bytes + FCS at 1 Mbit/s: 192 + 72 µs; a group frame is not acknowledged
    let air = airtime_us(LOWEST_BASIC, 9);
    for w in got.windows(2) {
        let gap = w[1].0 - w[0].0;
        assert!((air + aifs_us(AP_AIFSN)..=air + aifs_us(AP_AIFSN) + CW_MIN * SLOT_US).contains(&gap), "AIFS, a backoff and the airtime apart: {got:?}");
    }
    assert!(got[0].0 >= 1_000 + air, "delivered at its end");
    assert_eq!(l.rx_frames(), 3);
}

#[test]
fn the_link_reports_the_configured_rssi_and_rate() {
    let mut cfg = config();
    cfg.rssi_dbm = -63;
    let mut l = Station::default();
    let mut ap = VirtualAp::new(cfg, false);
    ap.next_beacon_us = 500;
    l.attach(Some(ap), None);
    let mut t = 500;
    let p = loop { if let Some(p) = l.rx_due(t, &FREE) { break p; } t += 1; };
    assert_eq!((p.meta.rssi_dbm, p.meta.noise_dbm, p.meta.phy), (-63, NOISE_FLOOR_DBM, LOWEST_BASIC), "a beacon, at the lowest basic rate");
    assert!(p.meta.timestamp_us >= 500 + airtime_us(LOWEST_BASIC, p.mpdus[0].len() + 4));
}

#[test]
fn a_station_frame_completes_after_contention_airtime_and_ack() {
    let mut l = link_with_queue(&[]);
    let mut frame = vec![0x08, 0x01, 0, 0];             // data to the DS
    frame.extend_from_slice(&config().bssid);
    frame.resize(24 + 1500, 0);
    let out = l.station_tx(&frame, TxVector { phy: Some(Phy::Ofdm { mbps: 54 }) }, 10_000);
    let air = airtime_us(Phy::Ofdm { mbps: 54 }, 1528);
    // the medium was idle for longer than AIFS: the frame goes at once (IEEE 802.11-2020 10.3.4.2)
    assert_eq!(out, TxOutcome { acked: true, done_at_us: 10_000 + air + ack_us(Phy::Ofdm { mbps: 54 }) });
    // the medium is the station's until then: the next frame contends after it
    assert_eq!(l.medium_free_us, out.done_at_us);
    let next = l.station_tx(&frame, TxVector { phy: Some(Phy::Ofdm { mbps: 54 }) }, 10_001);
    let min = out.done_at_us + aifs_us(STA_AIFSN) + air + ack_us(Phy::Ofdm { mbps: 54 });
    assert!((min..=min + CW_MIN * SLOT_US).contains(&next.done_at_us), "{next:?}, at least {min}");
}

#[test]
fn a_busy_ring_holds_the_air_for_50_ms_only() {
    let mut l = link_with_queue(&[(0, 0x80), (0, 0x80)]);
    let first = drain(&mut l, 1_000, 1, FREE)[0].0;
    assert!(drain(&mut l, first + 1, 1, BUSY).is_empty() || l.last_rx_us >= first + RX_STALL_US, "software has not recycled the last descriptor");
    let mut l = link_with_queue(&[(0, 0x80), (0, 0x80)]);
    let first = drain(&mut l, 1_000, 1, FREE)[0].0;
    let mut t = first + 1;
    let p = loop { if let Some(p) = l.rx_due(t, &BUSY) { break p; } t += 1; assert!(t < first + 60_000); };
    assert!(p.meta.timestamp_us >= first + RX_STALL_US, "after 50 ms the frame goes anyway");
}

#[test]
fn a_reboot_keeps_the_host_side_only() {
    let mut l = link_with_queue(&[(0, 0x80)]);
    let ap = l.ap.take();
    l.attach(ap, Some(VirtualNet::new(false)));
    l.set_relay(true);
    l.eth_tx.push(vec![1]); l.eth_rx.push(vec![2]);
    assert_eq!(drain(&mut l, 1_000, 1, FREE).len(), 1);
    l.rx_result(0, 0, 0); l.station_tx(&[0; 24], TxVector::default(), 2_000);
    let l = l.surviving_reboot();
    assert!(l.ap().is_some() && l.net().is_some() && l.relay(), "the access point, network and relay mode stay");
    assert_eq!((l.eth_tx.len(), l.eth_rx.len(), l.last_rx_us, l.net_polled_us, l.medium_free_us), (0, 0, 0, 0, 0), "queues and pacing start again");
    assert_eq!((l.tx_frames(), l.rx_frames(), l.rx_dropped(), l.tx_dropped()), (0, 0, 0, 0), "counts start again");
}
}
