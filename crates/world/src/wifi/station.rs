//! The station's link to the access point, behind the [`Air`] seam.

use super::phy::{ack_us, aifs_us, airtime_us, ampdu_length, block_ack_us, ACK_BYTES, SLOT_US};
use super::profile::{Aqm, Profile, RateControl, TxRetry};
use super::rate::{mediatek_rate_set, rate_set, Agbs, Minstrel, RateCtl, Stage, StaCaps, Stepper};
use std::collections::VecDeque;
use super::{data_to_eth, is_beacon, AirFrame, ApConfig, VirtualAp};
use crate::air::{Air, Phy, Ppdu, PpduId, RxMeta, RxView, TxOutcome, TxVector};
use crate::capture::{self, Direction, WifiFrame};
use crate::clock::SplitMix64;
use crate::radio::{wall_loss, Interferer, Medium, PathLoss, Pos, Source, SourceKind, Track, Wall};
use crate::net::{nat::Nat, VirtualNet};

/// The station's side of the air, the same behind every chip's MAC: the access point it hears, the
/// network behind that access point (or the host's Ethernet relay instead), the pacing of received
/// frames and the counts for the end-of-run report. Each chip's bus moves frames between this and
/// its own descriptors through [`Air`]; the descriptor and receive-header layouts are the chip's.
/// The bus attaches the access point and network through `SocBus::attach_wifi`, which also
/// refreshes the chip's own scheduling of WiFi work.
#[derive(Default, emu_snap::Snap)]
pub struct Station {
    /// the access point the station is with (or would be): its frames carry the data
    ap: Option<VirtualAp>,
    /// the other access points on the air: they beacon and answer probes, and the one the
    /// station associates with becomes `ap`
    others: Vec<VirtualAp>,
    /// the channel the station's radio is on, as its last probe request or the access point it
    /// addressed says (an approximation: the RF/PLL registers are not decoded); None at first
    tuned: Option<u8>,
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
    /// the PPDU handed to the adapter until its result: its id, what it carries, its end, its PHY
    delivered: Option<(PpduId, Kind, u64, Phy)>,
    /// QoS data for the station (TID 0) not yet acknowledged, in sequence order: the access
    /// point's software queue (ath9k's `ath_atx_tid`)
    txq: VecDeque<Mpdu>,
    /// a single frame that was not acknowledged, its tries so far and the access point sending it:
    /// it goes again first
    retry: Option<(Vec<u8>, u32)>,
    retry_from: usize,
    /// a BlockAckReq to send: the station's window is to move to this sequence number
    bar: Option<u16>,
    /// its tries so far; after the single-frame budget (`max_rate_tries`) it is dropped and the
    /// data goes on (mac80211 v6.12 `status.c`: a BAR that failed is kept as `failed_bar_ssn` and
    /// sent again once a later frame of the TID is acknowledged, `ieee80211_check_pending_bar`;
    /// the MT7915 sends BARs itself with a count limit, `MT_AGG_MRCR_BAR_CNT_LIMIT`, its value and
    /// what follows a failure being the firmware's: the same rule, **guess**)
    bar_tries: u32,
    bar_pending: Option<u16>,
    /// the access point's contention window: doubles on a failed exchange, back to CWmin on success
    cw: u64,
    /// what the air did, for the end-of-run report
    pub stats: AirStats,
    /// the access point's rate control for the station, and the hardware's run through the
    /// rate series of the aggregate on the air
    rc: Option<RateCtl>,
    series: Option<Series>,
    /// the first rate of the last series formed, for `--debug air`
    last_rate: Option<Phy>,
    /// CoDel's state for the station's queue (RFC 8289)
    codel: Codel,
    /// print what the access point's transmitter does (`--debug air`): rate changes, missing
    /// block-acks, subframes given up, drops
    pub log_air: bool,
    /// the radio medium between the access point and the device, once a command placed them;
    /// without it the link is the configuration's fixed one and nothing is lost
    pub medium: Option<Medium>,
    /// which MPDUs of the PPDU handed out arrived (their indices in it)
    arrived: Vec<usize>,
    /// the last emulated µs the air saw, for the host's view
    now_us: u64,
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
    /// the BLE peers on the same medium (`ble ...` commands)
    pub ble: crate::ble::Ble,
    /// the BR/EDR phone (`bt ...` commands)
    pub bt: crate::bt::Bt,
    /// power save (docs/world/ap.md, "Power save"): the station said it dozes (PM bit of its last
    /// frame to the access point), the PS-Polls not answered yet, and whether the group frames
    /// buffered for the last DTIM beacon may go now
    sta_ps: bool,
    ps_polls: u32,
    /// the rate of the station's last unicast data frame (100 kbit/s), for `--debug air`, and
    /// its unicast data frames by the rate its MAC sent them at
    last_sta_rate: Option<u32>,
    sta_rates: std::collections::BTreeMap<u32, u64>,
    /// the access point's queued data MPDUs the station acknowledged, by the rate they went at
    ap_rates: std::collections::BTreeMap<u32, u64>,
    group_release: bool,
    /// relayed frames that were too long or found the relay queue full
    tx_dropped: u64,
}

/// mac80211's per-station power-save buffer (`STA_MAX_TX_BUFFER`, sta_info.h).
const PS_BUFFER: usize = 64;

/// The lowest basic rate this access point advertises: 1 Mbit/s DSSS, long preamble.
const LOWEST_BASIC: Phy = Phy::Dsss { rate_100kbps: 10, short_preamble: false };
/// RTS: frame control, duration, RA, TA, FCS (IEEE 802.11-2020 9.3.1.2); the CTS is as long as an ACK.
const RTS_BYTES: usize = 20;

/// One `key=value` of the access point configuration (`ApConfig::parse`).
fn apply_option(cfg: &mut ApConfig, kv: &str) -> Result<(), String> {
    let parsed = ApConfig::parse(kv)?;
    let (key, _) = kv.split_once('=').ok_or_else(|| format!("{kv}: key=value"))?;
    match key {
        "ssid" => cfg.ssid = parsed.ssid,
        "psk" | "password" | "pass" => cfg.psk = parsed.psk,
        "chan" | "channel" | "ch" => cfg.channel = parsed.channel,
        "profile" => cfg.profile = parsed.profile,
        "rssi" => cfg.rssi_dbm = parsed.rssi_dbm,
        "rate" | "mcs" => { cfg.rate = parsed.rate; cfg.mcs = parsed.mcs; cfg.profile.rate_control = parsed.profile.rate_control; }
        _ => return Err(format!("{key}: not settable here")),
    }
    Ok(())
}

/// A receive descriptor's `has_data` bit (word 0 bit 30), the same on the S3, C3 and C6 MACs: the
/// hardware filled it and software has not recycled it yet.
pub const RX_DESC_HAS_DATA: u32 = 1 << 30;
/// The longest Ethernet frame the relay takes or gives, without FCS, and the relay queues' depth.
const RELAY_FRAME_MAX: usize = 1518;
const RELAY_QUEUE: usize = 64;
/// The noise floor in a 20 MHz channel: -174 dBm/Hz thermal noise + 10 log10(20 MHz) = -101 dBm,
/// plus a receiver noise figure of 7 dB (**guess**, docs/world/radio.md).
pub const NOISE_FLOOR_DBM: i8 = -94;
/// EDCA best effort of a station (hostapd.conf `wmm_ac_be_*`: aifs 3, cwmin 15). The access
/// point's come from its profile.
const STA_AIFSN: u64 = 3;
const CW_MIN: u64 = 15;
#[cfg(test)]
const AP_AIFSN: u64 = 3;

/// Tries of a subframe and of a single frame in the default profile (ath9k): see
/// [`Profile::subframe_tries`] and [`Profile::max_rate_tries`].
#[cfg(test)]
pub const SUBFRAME_TRIES: u32 = super::profile::OPENWRT_ATH9K.subframe_tries;

/// A QoS data MPDU in the access point's queue: its sequence number once it was first sent, and
/// when it was queued.
#[derive(Clone, Debug, emu_snap::Snap)]
struct Mpdu { seq: Option<u16>, frame: Vec<u8>, tries: u32, queued_us: u64 }

/// The hardware sending one aggregate (or one MPDU) along a multi-rate retry series: ath9k hands
/// the descriptor the rate series the rate control chose when the aggregate was formed
/// (`ath_buf_set_rate`: each series entry's `Tries` is the rate control's `count`), and the MAC
/// sends the same subframes again at the next try until a block-ack (or ACK) comes or the
/// series is used up. Only then does the driver see the result (`ath_tx_complete_aggr`).
#[derive(Clone, Debug, emu_snap::Snap)]
struct Series { chain: Vec<Stage>, sent: u32, n: usize }

impl Series {
    fn total(&self) -> u32 { self.chain.iter().map(|s| s.tries).sum() }
    /// The series entry the next try goes at, and its place in the series.
    fn stage(&self) -> Stage { self.chain[self.entry()] }
    fn entry(&self) -> usize {
        let mut k = self.sent;
        self.chain.iter().position(|s| { if k < s.tries { true } else { k -= s.tries; false } }).unwrap_or(self.chain.len() - 1)
    }
}

/// CoDel's state (RFC 8289, section 5).
#[derive(Clone, Copy, Debug, Default, emu_snap::Snap)]
struct Codel { first_above_us: u64, dropping: bool, drop_next_us: u64, count: u32, last_count: u32 }

/// What a PPDU of the access point's carries.
#[derive(Clone, Debug, PartialEq, Eq, emu_snap::Snap)]
enum Kind {
    /// a frame outside the queue (management, group, EAPOL, data without QoS), with its tries
    Single { tries: u32, unicast: bool },
    /// the first n MPDUs of the queue (an A-MPDU when n > 1), at this index of the rate set
    Queue { n: usize, rate: usize },
    /// a BlockAckReq moving the window to this sequence number
    Bar { ssn: u16 },
}

/// Tries of a unicast frame the station sends on the medium (**guess**).
const STA_TRIES: u32 = 7;

/// A PPDU of the access point's, from the moment it is chosen until its end.
#[derive(Clone, Debug, emu_snap::Snap)]
struct OnAir { id: PpduId, mpdus: Vec<Vec<u8>>, kind: Kind, phy: Phy, start_us: u64, end_us: u64, from: usize,
               /// the RTS/CTS before it, at this rate
               rts: Option<Phy> }

/// Counts of what happened on the air.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, emu_snap::Snap)]
pub struct AirStats {
    /// A-MPDUs and the MPDUs in them
    pub ampdus: u64, pub ampdu_mpdus: u64,
    /// frames and subframes sent again, and given up
    pub retries: u64, pub given_up: u64,
    /// A-MPDUs no block-ack answered, BlockAckReqs sent
    pub missing_ba: u64, pub bars: u64,
    /// packets dropped because the queue was full, and by its AQM (CoDel or the lifetime)
    pub queue_drops: u64, pub aqm_drops: u64,
    /// PPDUs the device missed while its radio was on BLE (coexistence)
    pub coex_lost: u64,
    /// frames dropped because the power-save buffer was full, frames released by a PS-Poll
    pub ps_drops: u64, pub ps_polls: u64,
}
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
        *self = Station { ap, net, relay: self.relay, clock: self.clock, medium: self.medium.take(), log_air: self.log_air, others: std::mem::take(&mut self.others), ble: std::mem::take(&mut self.ble), bt: std::mem::take(&mut self.bt), ..Default::default() };
        self.seed_draws();
    }
    /// The world's seed and epoch: NTP answers from this epoch, and the backoff draws come from
    /// this seed.
    pub fn set_clock(&mut self, clock: crate::Clock) {
        self.clock = clock;
        self.ble.set_clock(&clock);
        self.bt.set_clock(&clock);
        if let Some(n) = &mut self.net { n.clock = clock; }
        self.seed_draws();
    }
    fn seed_draws(&mut self) {
        self.cw = self.profile().cw_min;
        self.rc = None; self.series = None;
        self.ap_backoff = self.clock.stream(1, "ap-backoff");
        self.sta_backoff = self.clock.stream(2, "sta-backoff");
    }
    /// `attach` with a fresh access point for `cfg` and network, `nat` to the host if given;
    /// `log_frames` prints the access point's frames, `log_net` what the network answers.
    pub fn attach_new(&mut self, cfg: ApConfig, nat: Option<Nat>, log_frames: bool, log_net: bool, log_air: bool) {
        let mut net = VirtualNet::new(log_net);
        net.nat = nat;
        self.attach(Some(VirtualAp::new(cfg, log_frames)), Some(net));
        self.log_air = log_air;
    }
    /// What a guest reboot keeps: the host's access point, network and relay mode. The queues, the
    /// pacing and the counts start again.
    pub fn surviving_reboot(self) -> Self {
        let mut s = Station { ap: self.ap, net: self.net, relay: self.relay, clock: self.clock, log_air: self.log_air, medium: self.medium, others: self.others, ble: self.ble, bt: self.bt, ..Default::default() };
        s.bt.device_reset();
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
    fn ap_phy(&self, frame: &[u8]) -> Phy { self.ap_phy_of(frame, 0) }
    /// The same for a frame of access point `i` (0 the serving one): management frames at the
    /// lowest basic rate of its band.
    fn ap_phy_of(&self, frame: &[u8], i: usize) -> Phy {
        let data = frame.len() >= 24 && frame[0] & 0x0c == 0x08;
        let group = frame.len() >= 5 && frame[4] & 1 != 0;
        let eapol = data && frame.windows(8).take(48).any(|w| w == [0xaa, 0xaa, 0x03, 0, 0, 0, 0x88, 0x8e]);
        match self.ap_ref(i) { Some(ap) if data && !group && !eapol => ap.cfg.rate, Some(ap) => Self::lowest_basic_on(ap.cfg.channel), None => LOWEST_BASIC }
    }
    /// The lowest basic rate of a band: 1 Mbit/s DSSS, or 6 Mbit/s OFDM in 5 GHz.
    fn lowest_basic_on(channel: u8) -> Phy { if super::band5(channel) { Phy::Ofdm { mbps: 6 } } else { LOWEST_BASIC } }
    /// The serving access point's lowest basic rate.
    fn lowest_basic(&self) -> Phy { Self::lowest_basic_on(self.channel()) }
    /// A backoff of [0, cw] slots.
    fn backoff_us(rng: &mut SplitMix64, cw: u64) -> u64 { rng.below(cw + 1) * SLOT_US }
    /// The RTS before a try of `n` MPDUs at entry `entry` of its series, if one goes: before
    /// every A-MPDU where the profile says so (MediaTek), and before every try at a fallback
    /// entry where Minstrel asks for it, at the band's first bitrate, which mac80211 leaves for
    /// MCS data (`rts_cts_rate_idx` 0, rate.c `rate_fixup_ratelist`): 1 Mbit/s in 2.4 GHz, 6 in
    /// 5 GHz.
    fn rts(&self, n: usize, entry: usize) -> Option<Phy> {
        let p = self.profile();
        match p.rts_ampdu {
            Some(r) if n > 1 => Some(r),
            _ => (p.rts_on_fallback && entry > 0).then(|| self.lowest_basic()),
        }
    }
    /// The access point's profile.
    fn profile(&self) -> Profile { self.ap.as_ref().map_or_else(Profile::default, |ap| ap.cfg.profile) }
    /// The rate control, made when the first data needs it.
    fn rate_ctl(&mut self, now_us: u64) -> Option<&mut RateCtl> {
        let ap = self.ap.as_ref()?;
        let p = ap.cfg.profile;
        let rc = self.rc.get_or_insert_with(|| {
            let ht = ap.sta_ampdu_max.is_some();
            let caps = if ht { super::rate::StaCaps { ht, ..ap.sta_caps } } else { super::rate::StaCaps::default() };
            match p.rate_control {
                RateControl::MinstrelHt => {
                    RateCtl::Minstrel(Minstrel::new(StaCaps { he_mcs_max: None, ..caps }, p.max_rate_tries, p.mrr_rates, self.clock.stream(3, "ap-rate"), now_us))
                }
                RateControl::Stepper { fail_ppdus, per_down, per_up, up_after_us } =>
                    RateCtl::Stepper(Stepper::new(rate_set(caps), fail_ppdus, per_down, per_up, up_after_us, p.mrr_rates, p.max_rate_tries, now_us)),
                RateControl::Agbs { per_down, per_up, interval_us, quick_us } =>
                    RateCtl::Agbs(Agbs::new(mediatek_rate_set(caps), per_down, per_up, interval_us, quick_us, now_us)),
                RateControl::Fixed => RateCtl::Fixed(vec![if ht { Phy::Ht { mcs: ap.cfg.mcs, sgi: false, bw40: false } } else { ap.cfg.rate }]),
            }
        });
        Some(rc)
    }
    /// The channel the station's radio is taken to be on.
    pub fn tuned_channel(&self) -> Option<u8> { self.tuned }
    /// The rate data goes at now, for the report.
    pub fn data_rate_now(&self) -> Option<Phy> { self.rc.as_ref().map(RateCtl::current) }
    /// The queue's AQM on the first packet that has not been sent yet: CoDel (RFC 8289) drops
    /// from the head while packets have waited longer than its target for an interval; a
    /// lifetime drops what waited longer than it.
    fn aqm(&mut self, now_us: u64) {
        let aqm = self.profile().aqm;
        loop {
            let Some(i) = self.txq.iter().position(|m| m.seq.is_none()) else { return };
            let sojourn = now_us.saturating_sub(self.txq[i].queued_us);
            let drop = match aqm {
                Aqm::Lifetime { us } => sojourn > us,
                Aqm::Codel { target_us, interval_us } => {
                    let c = &mut self.codel;
                    let ok_to_drop = if sojourn < target_us || self.txq.len() - i <= 1 { c.first_above_us = 0; false }
                        else if c.first_above_us == 0 { c.first_above_us = now_us + interval_us; false }
                        else { now_us >= c.first_above_us };
                    let law = |t: u64, count: u32| t + (interval_us as f64 / (count.max(1) as f64).sqrt()) as u64;
                    if c.dropping {
                        if !ok_to_drop { c.dropping = false; false }
                        else if now_us >= c.drop_next_us { c.count += 1; c.drop_next_us = law(c.drop_next_us, c.count); true }
                        else { false }
                    } else if ok_to_drop {
                        c.dropping = true;
                        let delta = c.count.wrapping_sub(c.last_count);
                        c.count = if delta > 1 && now_us.saturating_sub(c.drop_next_us) < 16 * interval_us { delta } else { 1 };
                        c.drop_next_us = law(now_us, c.count);
                        c.last_count = c.count;
                        true
                    } else { false }
                }
            };
            if !drop { return; }
            self.txq.remove(i);
            self.stats.aqm_drops += 1;
        }
    }
    /// When the first of what waits to go on the air may go (0: now), beacons not counted. What is
    /// held for a dozing station waits for its PS-Poll, a frame that says it is awake, or a DTIM
    /// beacon: until one comes it is no reason to look at the air again.
    fn backlog(&self) -> Option<u64> {
        if self.retry.is_some() || self.bar.is_some() || !self.eth_rx.is_empty() || !self.txq.is_empty() && (!self.sta_ps || self.ps_polls > 0) { return Some(0); }
        let held = |f: &[u8]| self.sta_ps && f.len() >= 24 && f[0] & 0x0c == 0x08 && if f[4] & 1 != 0 { !self.group_release } else { self.ps_polls == 0 };
        let serving = self.ap.iter().flat_map(|ap| &ap.queue).filter(|a| !held(&a.frame));
        serving.chain(self.others.iter().flat_map(|ap| &ap.queue)).map(|a| a.at_us).min()
    }
    /// What the network sent goes to the access point: QoS data for the station into its queue
    /// (and, the first time, an ADDBA request for an HT station), the rest as single frames. In
    /// relay mode one frame at a time, when nothing else waits, as the relay paces its queue.
    fn ingest(&mut self, now_us: u64) {
        let Some(ap) = self.ap.as_mut() else { return };
        let eth_in = if self.relay {
            if ap.queue.is_empty() && self.txq.is_empty() && !self.eth_rx.is_empty() { vec![self.eth_rx.remove(0)] } else { Vec::new() }
        } else { std::mem::take(&mut self.eth_rx) };
        for e in eth_in {
            let Some(f) = ap.data_from_ds(&e) else { continue };
            if f[0] == 0x88 && f[4] & 1 == 0 {
                // a full queue drops what arrives (fq's and the firmware's limit, per profile)
                if self.txq.len() >= ap.cfg.profile.queue_limit { self.stats.queue_drops += 1; continue; }
                // while the station dozes the frames wait in its power-save buffer, 64 deep
                // (mac80211 STA_MAX_TX_BUFFER)
                if self.sta_ps && self.txq.len() >= PS_BUFFER { self.stats.ps_drops += 1; continue; }
                self.txq.push_back(Mpdu { seq: None, frame: f, tries: 0, queued_us: now_us });
                if ap.sta_ampdu_max.is_some() { ap.addba_request(now_us); }
            } else {
                // a group or non-QoS frame: the same limit (a station that never takes its frames
                // must not grow the queue for as long as the run goes on)
                if ap.queue.len() >= ap.cfg.profile.queue_limit { self.stats.queue_drops += 1; continue; }
                ap.queue.push(AirFrame { at_us: now_us, frame: f });
            }
        }
    }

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
    fn next_rx(&mut self, now_us: u64) -> Option<(Vec<u8>, usize)> {
        let mut due: Vec<(AirFrame, usize)> = Vec::new();
        let (ps, polls, txq) = (self.sta_ps, self.ps_polls, !self.txq.is_empty());
        let data = |f: &[u8]| f.len() >= 24 && f[0] & 0x0c == 0x08;
        let group = |f: &[u8]| f[4] & 1 != 0;
        if let Some(ap) = self.ap.as_mut() {
            // the TIM of the next beacon: what waits for a dozing station
            ap.tim_unicast = ps && (txq || ap.queue.iter().any(|a| data(&a.frame) && !group(&a.frame)));
            ap.tim_group = ps && ap.queue.iter().any(|a| data(&a.frame) && group(&a.frame));
        }
        for i in 0..self.ap_count() {
            let hears = self.hears(i);
            let Some(ap) = self.ap_at(i) else { continue };
            // an access point on another channel sends all the same; the station does not hear it
            let frames = ap.step(now_us);
            if i == 0 && std::mem::take(&mut ap.dtim_sent) { self.group_release = true; }
            if hears { due.extend(frames.into_iter().map(|f| (f, i))); }
        }
        if ps {
            // a dozing station's data waits: unicast for a PS-Poll (or until it wakes), group
            // frames for the next DTIM beacon (IEEE 802.11-2020 11.2.3)
            let release_group = self.group_release;
            let mut held = Vec::new();
            let mut polls = polls;
            for (a, i) in std::mem::take(&mut due) {
                let ok = i != 0 || !data(&a.frame) || if group(&a.frame) { release_group } else if polls > 0 { polls -= 1; true } else { false };
                if ok { due.push((a, i)); } else { held.push(a); }
            }
            self.ps_polls = polls;
            if !held.is_empty() { if let Some(ap) = self.ap.as_mut() { ap.queue.extend(held); } }
            if self.ap.as_ref().is_none_or(|ap| !ap.queue.iter().any(|a| data(&a.frame) && group(&a.frame))) { self.group_release = false; }
        }
        if due.is_empty() { return None; }
        due.sort_by_key(|(a, i)| (is_beacon(&a.frame), a.at_us, *i));
        let (first, from) = due.remove(0);
        for (f, i) in due { if let Some(ap) = self.ap_at(i) { ap.queue.push(f); } }
        Some((first.frame, from))
    }

    /// Put the next PPDU on the air if something is due and the medium lets it: it starts after
    /// AIFS and a backoff once the medium is idle, and is delivered at its end. First a frame
    /// that failed, then a BlockAckReq, then management and other single frames (beacons last),
    /// then the queue: as an A-MPDU of what the block-ack window, the station's A-MPDU length and
    /// 4 ms of airtime allow, or one MPDU without an agreement. `paced` (the S3, C3 and C6) holds
    /// the air while the ring is busy and sends one MPDU at a time.
    fn schedule(&mut self, now_us: u64, rx: &RxView) {
        if self.on_air.is_some() || now_us < self.medium_free_us { return; }
        if rx.paced && rx.free_descriptors == 0 && now_us.wrapping_sub(self.last_rx_us) < RX_STALL_US { return; }
        self.ingest(now_us);
        if (self.sta_ps || !self.txq.is_empty() || self.bar.is_some() || self.series.is_some()) && self.ap.as_ref().is_some_and(|ap| ap.state != super::StaState::Associated) { self.forget_data(); }
        let mut from = 0;
        // a try at a fallback entry of the series goes behind an RTS/CTS exchange where the profile
        // says so
        let mut rts = None;
        let (mpdus, kind, phy) = if let Some((frame, tries)) = self.retry.take() {
            let phy = self.ap_phy_of(&frame, self.retry_from);
            from = self.retry_from;
            (vec![frame], Kind::Single { tries, unicast: true }, phy)
        } else if let Some(ssn) = self.bar {
            let Some(ap) = &self.ap else { return };
            let f = ap.block_ack_req(ssn);
            let low = self.lowest_basic();
            (vec![f], Kind::Bar { ssn }, low)
        } else if let Some((frame, i)) = self.next_rx(now_us) {
            from = i;
            let phy = self.ap_phy_of(&frame, i);
            let unicast = frame.len() >= 5 && frame[4] & 1 == 0;
            (vec![frame], Kind::Single { tries: 0, unicast }, phy)
        } else if let Some(s) = self.series.clone() {
            // the hardware's next try of the aggregate on the air: the same subframes, the series'
            // rate for this try
            let stage = s.stage();
            rts = self.rts(s.n, s.entry());
            let phy = self.rc.as_ref().map_or(self.lowest_basic(), |rc| rc.rates()[stage.rate]);
            (self.txq.iter().take(s.n).map(|m| m.frame.clone()).collect(), Kind::Queue { n: s.n, rate: stage.rate }, phy)
        } else if { self.aqm(now_us); !self.txq.is_empty() && !(self.sta_ps && self.ps_polls == 0) && !self.ap.as_mut().is_some_and(|ap| ap.holding_for_addba(now_us)) } {
            let polled = self.sta_ps;
            if polled { self.ps_polls -= 1; self.stats.ps_polls += 1; }
            let max_rate_tries = self.profile().max_rate_tries;
            let per_mpdu = self.profile().tx_retry == TxRetry::PerMpdu;
            let head_tries = self.txq[0].tries;
            let Some(rc) = self.rate_ctl(now_us) else { return };
            // MediaTek's MAC: the PPDU goes at the head MPDU's entry of the firmware's table, an
            // A-MPDU only at an HT or HE entry; ath9k: along the series the rate control chose
            let mpdu_rate = if per_mpdu { rc.mpdu_rate(head_tries) } else { None };
            let chain = match mpdu_rate { Some(rate) => vec![Stage { rate, tries: 1 }], None => rc.chain(now_us, max_rate_tries) };
            let rates: Vec<Phy> = chain.iter().map(|s| rc.rates()[s.rate]).collect();
            let (phy, rate) = (rates[0], chain[0].rate);
            // ath9k aggregates only when every series entry is an HT rate and the PPDU is no rate
            // control probe (`ath_lookup_rate`), and fits the aggregate in 4 ms at the slowest of them
            let probe = matches!(rc, RateCtl::Minstrel(m) if m.sampling);
            let all_ht = rates.iter().all(|r| matches!(r, Phy::Ht { .. } | Phy::He { .. }));
            let slowest = *rates.iter().max_by_key(|&&r| airtime_us(r, 1538)).unwrap_or(&phy);
            // a PS-Poll releases one frame (11.2.3.5)
            let window = self.ap.as_ref().and_then(|ap| ap.tx_window()).filter(|_| !rx.paced && all_ht && !probe && !polled);
            let ampdu_max_us = self.profile().ampdu_max_us;
            let ap = self.ap.as_mut().expect("a queue needs an access point");
            let number = |m: &mut Mpdu, ap: &mut VirtualAp| {
                if m.seq.is_none() { let s = ap.take_qos_seq(); m.seq = Some(s); m.frame[22..24].copy_from_slice(&(s << 4).to_le_bytes()); }
            };
            number(&mut self.txq[0], ap);
            // More Data (bit 13, outside CCMP's AAD): more waits for the dozing station
            if polled { if self.txq.len() > 1 { self.txq[0].frame[1] |= 0x20; } else { self.txq[0].frame[1] &= !0x20; } }
            let n = match window {
                Some((w, most)) => {
                    let first = self.txq[0].seq.unwrap_or(0);
                    let max_len = ap.sta_ampdu_max.unwrap_or(8191);
                    let mut n = 1;
                    while n < self.txq.len() && n < most && (self.txq[n].seq.unwrap_or(ap.seq_tid0).wrapping_sub(first) & 0xfff) < w {
                        let len = ampdu_length(self.txq.iter().take(n + 1).map(|m| m.frame.len() + 4));
                        if len > max_len || airtime_us(slowest, len) > ampdu_max_us { break; }
                        number(&mut self.txq[n], ap);
                        n += 1;
                    }
                    n
                }
                None => 1,
            };
            if self.log_air && self.last_rate != Some(phy) && !probe {
                let series: Vec<String> = chain.iter().zip(&rates).map(|(s, r)| format!("{:.1}x{}", super::phy::rate_100kbps(*r) as f64 / 10.0, s.tries)).collect();
                let how = if mpdu_rate.is_some() { format!("{n} MPDUs, the head's try {}", head_tries + 1) } else { format!("series {}", series.join(" ")) };
                eprintln!("[air] {now_us} us: data at {:.1} Mbit/s, {how}", super::phy::rate_100kbps(phy) as f64 / 10.0);
                self.last_rate = Some(phy);
            }
            self.series = mpdu_rate.is_none().then_some(Series { chain, sent: 0, n });
            rts = self.rts(n, 0);
            (self.txq.iter().take(n).map(|m| m.frame.clone()).collect(), Kind::Queue { n, rate }, phy)
        } else { return };
        // the Retry bit of what goes again (9.2.4.1.6), and the Duration of the response (9.2.5.2)
        let mut mpdus = mpdus;
        let duration = match &kind { Kind::Single { unicast: false, .. } => 0, _ if mpdus.len() > 1 || matches!(kind, Kind::Bar { .. }) => block_ack_us(phy), _ => ack_us(phy) } as u16;
        for (i, m) in mpdus.iter_mut().enumerate() {
            let again = match &kind {
                Kind::Single { tries, .. } => *tries > 0,
                Kind::Queue { .. } => self.txq[i].tries > 0 || self.series.as_ref().is_some_and(|s| s.sent > 0),
                Kind::Bar { .. } => self.bar_tries > 0,
            };
            if again { m[1] |= 0x08; }
            m[2..4].copy_from_slice(&duration.to_le_bytes());
        }
        let len = if mpdus.len() > 1 { ampdu_length(mpdus.iter().map(|m| m.len() + 4)) } else { mpdus[0].len() + 4 };
        let start = now_us.max(self.medium_free_us + aifs_us(self.profile().aifsn) + Self::backoff_us(&mut self.ap_backoff, self.cw));
        let start = start.max(self.busy_until(start));
        // the RTS, SIFS, the station's CTS at the same rate (the ESP32 answers one while its ring
        // is full, MicroStation's capture), SIFS
        let rts_us = rts.map_or(0, |r| airtime_us(r, RTS_BYTES) + super::phy::SIFS_US + airtime_us(r, ACK_BYTES) + super::phy::SIFS_US);
        let start_us = start + rts_us;
        let end_us = start_us + airtime_us(phy, len);
        let unicast = !matches!(kind, Kind::Single { unicast: false, .. });
        // the medium carries the PPDU and the station's ACK or BlockAck
        self.medium_free_us = end_us + if !unicast { 0 } else if mpdus.len() > 1 || matches!(kind, Kind::Bar { .. }) { block_ack_us(phy) } else { ack_us(phy) };
        if mpdus.len() > 1 { self.stats.ampdus += 1; self.stats.ampdu_mpdus += mpdus.len() as u64; }
        self.next_id += 1;
        self.on_air = Some(OnAir { id: self.next_id, mpdus, kind, phy, start_us, end_us, from, rts });
    }

    /// What the station's MAC took of the PPDU: an ACK or a (partial) BlockAck when it took
    /// anything, nothing when it took nothing; and what the access point does about it.
    fn settle(&mut self, kind: Kind, accepted: u64, end_us: u64, phy: Phy) {
        let mut failed = false;
        let profile = self.profile();
        match kind {
            Kind::Single { tries, unicast } => {
                if accepted & 1 != 0 { self.rx_frames += 1; } else {
                    self.rx_dropped += 1;
                    if unicast {
                        failed = true;
                        if tries + 1 < profile.single_tries() { self.stats.retries += 1; } else { self.stats.given_up += 1; }
                    }
                }
            }
            Kind::Bar { ssn } => {
                if accepted & 1 != 0 { self.rx_frames += 1; self.stats.bars += 1; self.bar = None; self.bar_tries = 0; } else {
                    self.rx_dropped += 1; failed = true;
                    self.bar_tries += 1;
                    if self.log_air { eprintln!("[air] {end_us} us: no ACK for the BlockAckReq to {ssn} (try {} of {})", self.bar_tries, profile.max_rate_tries); }
                    if self.bar_tries >= profile.max_rate_tries {
                        // dropped; sent again once a later frame is acknowledged
                        self.bar = None; self.bar_tries = 0; self.bar_pending = Some(ssn);
                    }
                }
            }
            Kind::Queue { n, rate } => {
                let acked = (accepted & ((1u64 << n) - 1)).count_ones();
                self.rx_frames += acked as u64; self.rx_dropped += (n as u32 - acked) as u64;
                if acked > 0 {
                    *self.ap_rates.entry(super::phy::rate_100kbps(phy)).or_default() += acked as u64;
                    // a BlockAckReq that failed goes again after an acknowledged frame
                    if self.bar.is_none() { self.bar = self.bar_pending.take(); }
                }
                if acked == 0 { failed = true; if n > 1 { self.stats.missing_ba += 1; } }
                if self.series.is_none() && profile.tx_retry == TxRetry::PerMpdu {
                    self.complete_mpdus(n, rate, accepted, acked, end_us, phy, profile);
                } else {
                    let Some(mut s) = self.series.take() else { return };
                    s.sent += 1;
                    if self.log_air && acked == 0 { eprintln!("[air] {end_us} us: no {} for {n} MPDUs at {:.1} Mbit/s (try {} of {})", if n > 1 { "block-ack" } else { "ACK" }, super::phy::rate_100kbps(phy) as f64 / 10.0, s.sent, s.total()); }
                    if acked == 0 && s.sent < s.total() {
                        // the hardware tries again along its series; the driver sees nothing yet
                        self.stats.retries += 1;
                        self.series = Some(s);
                    } else {
                        self.complete_series(s, accepted, acked, end_us, profile);
                    }
                }
            }
        }
        if failed {
            // no ACK: the exchange ended at the ACK timeout, and the contention window doubles
            self.medium_free_us = end_us + super::phy::SIFS_US + SLOT_US + if matches!(phy, Phy::Dsss { .. }) { 192 } else { 25 };
            self.cw = (2 * self.cw + 1).min(profile.cw_max);
        } else {
            self.cw = profile.cw_min;
        }
    }

    /// The driver's view once the hardware is done with an aggregate (ath9k
    /// `ath_tx_complete_aggr`, Linux v6.12): each unacknowledged subframe whose retries are still
    /// under the profile's limit (`ATH_MAX_SW_RETRIES`, checked before the series' tries are added
    /// by `ath_tx_set_retry`) is sent again in a later aggregate; the others are given up, and a
    /// BlockAckReq moves the recipient's window to one past the last given up (`ath_send_bar`).
    /// Without a block-ack agreement there is no software retry: what the series did not deliver
    /// is lost. The rate control learns how many tries went at each series entry and how many
    /// subframes were acknowledged (`ath_tx_rc_status`), but in ath9k only when a subframe of the
    /// aggregate completed, acknowledged or given up: an aggregate that is all sent again reports
    /// nothing (`rc_update` with `acked_cnt == 1 || txfail_cnt == 1`). Rate control in firmware
    /// (`status_on_completion` false) sees every aggregate.
    fn complete_series(&mut self, s: Series, accepted: u64, acked: u32, end_us: u64, profile: Profile) {
        let n = s.n;
        let aggregating = self.ap.as_ref().is_some_and(|ap| ap.aggregating().is_some());
        let mut kept = VecDeque::with_capacity(self.txq.len());
        let mut last_given_up: Option<u16> = None;
        let mut completed = acked > 0;
        for (i, mut m) in std::mem::take(&mut self.txq).into_iter().enumerate() {
            if i >= n || accepted & (1 << i) != 0 { if i >= n { kept.push_back(m); } continue; }
            // ath9k checks its software retries before it adds the series' tries
            // (`ath_tx_complete_aggr`). The Broadcom guesses take the same rule; MediaTek's MAC
            // counts per MPDU instead (`complete_mpdus`)
            if aggregating && m.tries < profile.subframe_tries { m.tries += s.sent; self.stats.retries += 1; kept.push_back(m); }
            else { completed = true; self.stats.given_up += 1; last_given_up = m.seq.or(last_given_up); }
        }
        self.txq = kept;
        let before = self.rc.as_ref().map(RateCtl::current);
        if let Some(rc) = self.rc.as_mut().filter(|_| completed || !profile.status_on_completion) {
            // the entries tried and how often
            let mut left = s.sent;
            let mut used = Vec::with_capacity(s.chain.len());
            for st in &s.chain {
                let count = left.min(st.tries);
                if count == 0 { break; }
                left -= count;
                used.push(Stage { rate: st.rate, tries: count });
            }
            rc.tx_status(&used, acked, n as u32, end_us);
        }
        if self.log_air {
            let after = self.rc.as_ref().map(RateCtl::current);
            if after != before { if let (Some(b), Some(a)) = (before, after) { eprintln!("[air] {end_us} us: data rate {:.1} -> {:.1} Mbit/s", super::phy::rate_100kbps(b) as f64 / 10.0, super::phy::rate_100kbps(a) as f64 / 10.0); } }
        }
        if let (Some(seq), true) = (last_given_up, aggregating) {
            self.bar = Some((seq + 1) & 0xfff);
            self.bar_tries = 0; self.bar_pending = None;
            if self.log_air { eprintln!("[air] {end_us} us: subframes given up after {} tries; BlockAckReq to {}", profile.subframe_tries, (seq + 1) & 0xfff); }
        }
    }

    /// MediaTek's MAC once a PPDU of the queue is done (`TxRetry::PerMpdu`): each MPDU of it
    /// that was not acknowledged counts one more transmission and goes again at the next entry of
    /// the firmware's table, until it has had `subframe_tries` (`MT_TXD3_REM_TX_COUNT` 15); then
    /// it is given up, and under a block-ack agreement a BlockAckReq moves the station's window
    /// past it. An MPDU's count goes on across A-MPDU and single transmissions; once the entry is
    /// a legacy rate the head goes alone, so the frames of a failed A-MPDU are given up one at a
    /// time. The firmware hears of every PPDU (`rate::Agbs::tx_status`).
    #[allow(clippy::too_many_arguments)]
    fn complete_mpdus(&mut self, n: usize, rate: usize, accepted: u64, acked: u32, end_us: u64, phy: Phy, profile: Profile) {
        let aggregating = self.ap.as_ref().is_some_and(|ap| ap.aggregating().is_some());
        let head_tries = self.txq.front().map_or(0, |m| m.tries);
        let mut kept = VecDeque::with_capacity(self.txq.len());
        let mut last_given_up: Option<u16> = None;
        for (i, mut m) in std::mem::take(&mut self.txq).into_iter().enumerate() {
            if i >= n { kept.push_back(m); continue; }
            if accepted & (1 << i) != 0 { continue; }
            m.tries += 1;
            if m.tries < profile.subframe_tries { self.stats.retries += 1; kept.push_back(m); }
            else { self.stats.given_up += 1; last_given_up = m.seq.or(last_given_up); }
        }
        self.txq = kept;
        if self.log_air && acked == 0 {
            eprintln!("[air] {end_us} us: no {} for {n} MPDUs at {:.1} Mbit/s (try {} of {})", if n > 1 { "block-ack" } else { "ACK" }, super::phy::rate_100kbps(phy) as f64 / 10.0, head_tries + 1, profile.subframe_tries);
        }
        let before = self.rc.as_ref().map(RateCtl::current);
        if let Some(RateCtl::Agbs(a)) = self.rc.as_mut() { a.tx_status(rate, n as u32, acked, end_us); }
        if self.log_air {
            let after = self.rc.as_ref().map(RateCtl::current);
            if after != before { if let (Some(b), Some(a)) = (before, after) { eprintln!("[air] {end_us} us: data rate {:.1} -> {:.1} Mbit/s", super::phy::rate_100kbps(b) as f64 / 10.0, super::phy::rate_100kbps(a) as f64 / 10.0); } }
        }
        if let (Some(seq), true) = (last_given_up, aggregating) {
            self.bar = Some((seq + 1) & 0xfff);
            self.bar_tries = 0; self.bar_pending = None;
            if self.log_air { eprintln!("[air] {end_us} us: subframes given up after {} tries; BlockAckReq to {}", profile.subframe_tries, (seq + 1) & 0xfff); }
        }
    }

    /// The channel the serving access point is on.
    fn channel(&self) -> u8 { self.ap.as_ref().map_or(1, |ap| ap.cfg.channel) }
    /// Access point `i`: 0 the serving one, then the others.
    /// Coexistence: the radio is WiFi's while the station is associated and awake (the device's
    /// arbiter gives WiFi its slice), BLE's otherwise (`world::ble::Ble::granted`).
    fn note_wifi_radio(&mut self, now_us: u64) {
        let on = !self.sta_ps && self.ap.as_ref().is_some_and(|ap| ap.state == super::StaState::Associated);
        self.ble.wifi_radio(now_us, on);
    }
    fn ap_ref(&self, i: usize) -> Option<&VirtualAp> { if i == 0 { self.ap.as_ref() } else { self.others.get(i - 1) } }
    fn ap_at(&mut self, i: usize) -> Option<&mut VirtualAp> { if i == 0 { self.ap.as_mut() } else { self.others.get_mut(i - 1) } }
    fn ap_count(&self) -> usize { 1 + self.others.len() }
    /// Whether the station hears access point `i`: on its channel, and switched on.
    fn hears(&self, i: usize) -> bool { self.ap_ref(i).is_some_and(|ap| ap.enabled && self.tuned.is_none_or(|c| c == ap.cfg.channel)) }
    /// The access point with this name.
    fn ap_named(&mut self, name: &str) -> Option<&mut VirtualAp> {
        if self.ap.as_ref().is_some_and(|ap| ap.name == name) { return self.ap.as_mut(); }
        self.others.iter_mut().find(|ap| ap.name == name)
    }
    /// Station `frame` at access point `i` (it arrived there at `end`); the one the station
    /// associates with becomes the serving access point, and the one it leaves forgets it.
    /// Neighbour elements for every other access point with the serving one's SSID.
    fn neighbors(&self, of: usize, preference: bool) -> Vec<Vec<u8>> {
        let Some(me) = self.ap_ref(of) else { return Vec::new() };
        (0..self.ap_count()).filter(|&i| i != of).filter_map(|i| self.ap_ref(i))
            .filter(|ap| ap.enabled && ap.cfg.ssid == me.cfg.ssid).map(|ap| ap.neighbor_element(preference.then_some(255))).collect()
    }
    /// The station left its access point or came to another: what waited for it is gone, and it
    /// starts awake.
    fn forget_data(&mut self) {
        self.txq.clear(); self.retry = None; self.bar = None; self.bar_tries = 0; self.bar_pending = None; self.series = None; self.rc = None;
        self.sta_ps = false; self.ps_polls = 0;
    }
    fn deliver_to_ap(&mut self, i: usize, frame: &[u8], end: u64) -> Option<Vec<u8>> {
        // an 802.11k Neighbor Report Request (Radio Measurement action 4) to an access point that
        // offers neighbour reports: the response lists the other access points of its SSID
        if frame.len() >= 27 && frame[0] == 0xd0 && frame[24] == 5 && frame[25] == 4 && self.ap_ref(i).is_some_and(|ap| ap.cfg.profile.roaming && ap.state == super::StaState::Associated) {
            let n = self.neighbors(i, false);
            if let Some(ap) = self.ap_at(i) { ap.neighbor_report(frame[26], &n, end); }
            return None;
        }
        let out = self.ap_at(i)?.on_station_tx(frame, end);
        if i > 0 && self.others[i - 1].state == super::StaState::Associated {
            let new = self.others.remove(i - 1);
            if let Some(mut old) = self.ap.replace(new) {
                old.forget_station();
                self.others.push(old);
            }
            // the data path starts again with the new access point
            self.forget_data();
            if self.log_air { eprintln!("[air] {end} us: associated with {}", self.ap.as_ref().map_or("?", |ap| ap.name.as_str())); }
            return None;
        }
        if i == 0 { out } else { None }
    }
    /// Until when an interferer above the CCA threshold holds the medium at `at_us` (or `at_us`).
    fn busy_until(&self, at_us: u64) -> u64 { self.medium.as_ref().and_then(|m| m.busy_until(self.channel(), at_us)).unwrap_or(at_us) }
    fn sources_named(&self, name: &str) -> Option<usize> { self.medium.as_ref()?.sources.iter().position(|s| s.name == name) }
    pub fn medium_mut(&mut self) -> &mut Medium {
        let rng = self.clock.stream(4, "medium");
        self.medium.get_or_insert_with(|| Medium::new(2.0, rng))
    }

    /// A scenario command for the world (docs/world/README.md, "Scenarios and live control"), at `now_us`:
    ///
    /// - `device at X,Y [floor N]`, `ap at X,Y [floor N]`: put it there (metres);
    /// - `move device|ap to X,Y [speed M/S]`: go there in a straight line (at once without a speed);
    /// - `wall X1,Y1 X2,Y2 [drywall|brick|concrete|NdB]`;
    /// - `interference chan=N power=DBM for T[ms|s]`: something else on the air from now;
    /// - `pathloss tgax` or `pathloss logdist N`;
    /// - `medium off`: back to the fixed link;
    /// - `ap NAME [ssid=S] [psk=P] [chan=N] [profile=P] [at X,Y]`: another access point (the
    ///   serving one is AP1), `ap NAME off|on`, `ap NAME deauth [reason=N]`, `ap NAME rekey`, `ap NAME btm TARGET [disassoc=N]`, `move ap NAME to X,Y`;
    /// - `net captive on|off`: a captive portal in front of the network.
    ///
    /// The first command makes the medium: the access point at the origin, the device 2 m east.
    /// Returns what it did, for the log.
    pub fn command(&mut self, cmd: &str, now_us: u64) -> Result<String, String> {
        let w: Vec<&str> = cmd.split_whitespace().collect();
        let point = |s: &str| -> Result<Pos, String> {
            let (x, y) = s.split_once(',').ok_or_else(|| format!("{s}: expected X,Y in metres"))?;
            Ok(Pos::new(x.parse().map_err(|_| format!("{x}: not a number"))?, y.parse().map_err(|_| format!("{y}: not a number"))?))
        };
        let floor = |rest: &[&str]| -> Result<i32, String> {
            match rest { ["floor", f, ..] => f.parse().map_err(|_| format!("{f}: not a floor")), _ => Ok(0) }
        };
        match w.as_slice() {
            ["medium", "off"] => { self.medium = None; Ok("the fixed link again".into()) }
            ["bt", ..] => {
                let (m, bt) = self.bt_parts();
                bt.command(cmd.trim_start()[2..].trim(), m, now_us)
            }
            ["ble", rest @ ..] => {
                self.medium_mut();
                self.ble.command(rest, self.medium.as_ref().unwrap(), now_us)
            }
            ["move", "ble", name, "to", p, rest @ ..] => {
                let pos = point(p)?;
                let speed = match rest { ["speed", v, ..] => v.parse().map_err(|_| format!("{v}: not a speed"))?, _ => 0.0 };
                let peer = self.ble.peer_named(name).ok_or_else(|| format!("no BLE peer {name}"))?;
                let floor = peer.at.pos(now_us).floor;
                peer.at.move_to(Pos { floor, ..pos }, speed, now_us);
                Ok(format!("{name} moving to {},{} at {speed} m/s", pos.x, pos.y))
            }
            [who @ ("device" | "ap"), "at", p, rest @ ..] => {
                let mut pos = point(p)?; pos.floor = floor(rest)?;
                self.medium_mut();
                if *who == "device" { self.medium_mut().device.move_to(pos, 0.0, now_us) } else if let Some(ap) = self.ap.as_mut() { ap.at.move_to(pos, 0.0, now_us) }
                Ok(format!("{who} at {},{} floor {}", pos.x, pos.y, pos.floor))
            }
            ["move", who @ ("device" | "ap"), rest @ ..] => {
                // `move device to X,Y`, `move ap to X,Y` (the serving one), `move ap NAME to X,Y`
                let (name, rest) = match rest { ["to", ..] => (None, rest), [n, r @ ..] => (Some(*n), r), [] => (None, rest) };
                let ["to", p, rest @ ..] = rest else { return Err("move ... to X,Y [speed M/S]".into()) };
                let pos = point(p)?;
                let speed = match rest { ["speed", v, ..] => v.parse().map_err(|_| format!("{v}: not a speed"))?, _ => 0.0 };
                self.medium_mut();
                let track = if *who == "device" { &mut self.medium.as_mut().unwrap().device }
                    else if let Some(n) = name { &mut self.ap_named(n).ok_or_else(|| format!("no access point {n}"))?.at }
                    else { &mut self.ap.as_mut().ok_or("no access point")?.at };
                let floor = track.pos(now_us).floor;
                track.move_to(Pos { floor, ..pos }, speed, now_us);
                Ok(format!("{} moving to {},{} at {speed} m/s", name.unwrap_or(who), pos.x, pos.y))
            }
            ["net", "ping", "off"] => {
                let net = self.net.as_mut().ok_or("no network")?;
                let p = net.pinger.take().ok_or("not pinging")?;
                Ok(p.summary())
            }
            ["net", "ping", "every", ms] => {
                // the gateway pings the station: downlink latency, power save (docs/world/ap.md)
                let ms: f64 = ms.trim_end_matches("ms").parse().map_err(|_| format!("{ms}: milliseconds"))?;
                if ms < 1.0 { return Err("every 1 ms at least".into()); }
                let net = self.net.as_mut().ok_or("no network")?;
                net.pinger = Some(crate::net::Pinger::new((ms * 1000.0) as u64, now_us));
                Ok(format!("the gateway pings the station every {ms} ms"))
            }
            ["net", "captive", on @ ("on" | "off")] => {
                let net = self.net.as_mut().ok_or("no network")?;
                net.captive = *on == "on";
                if net.captive { net.endpoints.reopen_portal(); }
                Ok(format!("captive portal {on}"))
            }
            ["ap", name, "btm", target, rest @ ..] => {
                // 802.11v: ask the station to move to `target` within `disassoc=N` beacon intervals
                let disassoc: u16 = match rest { [d, ..] => d.trim_start_matches("disassoc=").parse().map_err(|_| format!("{d}: disassoc=N"))?, [] => 10 };
                let t = (0..self.ap_count()).find(|&i| self.ap_ref(i).is_some_and(|a| a.name == *target)).ok_or_else(|| format!("no access point {target}"))?;
                let cand = self.ap_ref(t).unwrap().neighbor_element(Some(255));
                let ap = self.ap_named(name).ok_or_else(|| format!("no access point {name}"))?;
                if !ap.cfg.profile.roaming { return Err(format!("{name}'s profile ({}) has no BSS transition management", ap.cfg.profile.name)); }
                if ap.state != super::StaState::Associated { return Err(format!("the station is not with {name}")); }
                ap.btm_request(&[cand], disassoc, now_us);
                Ok(format!("{name} asks the station to move to {target}"))
            }
            ["ap", name, "off"] => { let ap = self.ap_named(name).ok_or_else(|| format!("no access point {name}"))?; ap.enabled = false; Ok(format!("{name} off the air")) }
            ["ap", name, "on"] => { let ap = self.ap_named(name).ok_or_else(|| format!("no access point {name}"))?; ap.enabled = true; Ok(format!("{name} on the air")) }
            ["ap", name, "deauth", rest @ ..] => {
                let reason = match rest { [r, ..] => r.trim_start_matches("reason=").parse().map_err(|_| format!("{r}: reason=N"))?, [] => 3 };
                let ap = self.ap_named(name).ok_or_else(|| format!("no access point {name}"))?;
                ap.deauth(reason, now_us);
                Ok(format!("{name} deauthenticates the station, reason {reason}"))
            }
            ["ap", name, "rekey"] => {
                let ap = self.ap_named(name).ok_or_else(|| format!("no access point {name}"))?;
                ap.rekey_group(now_us)?;
                Ok(format!("{name} gives the station a new group key"))
            }
            ["ap", name, args @ ..] if *name != "at" => {
                // `ap NAME [ssid=S] [psk=P] [chan=N] [profile=P] [at X,Y]`: a new access point, or
                // changes to one (its configuration starts as the serving one's)
                let mut it = args.iter();
                let mut pos = None;
                let mut spec = Vec::new();
                while let Some(a) = it.next() {
                    if *a == "at" { pos = Some(point(it.next().ok_or("at X,Y")?)?); } else { spec.push(*a); }
                }
                let exists = self.ap_named(name).is_some();
                if !exists {
                    let base = self.ap.as_ref().ok_or("no access point to copy")?.cfg.clone();
                    let n = self.others.len() as u8 + 2;
                    let mut cfg = ApConfig { bssid: [0x02, 0x53, 0x49, 0x4d, 0x00, n], ..base };
                    for kv in &spec { apply_option(&mut cfg, kv)?; }
                    let log = self.logs_frames();
                    let mut ap = VirtualAp::new(cfg, log);
                    ap.name = name.to_string();
                    ap.next_beacon_us = now_us + 1_000 + 7_919 * n as u64;   // beacons not in step with the others
                    self.others.push(ap);
                } else if !spec.is_empty() {
                    return Err(format!("{name} exists: only `at`, `on`, `off` and `deauth` change it"));
                }
                if let Some(p) = pos { self.medium_mut(); self.ap_named(name).unwrap().at.move_to(p, 0.0, now_us); }
                let ap = self.ap_named(name).unwrap();
                Ok(format!("{name}: \"{}\" on channel {}, BSSID {}", ap.cfg.ssid, ap.cfg.channel, super::mac_str(&ap.cfg.bssid)))
            }
            ["wall", a, b, rest @ ..] => {
                let (a, b) = (point(a)?, point(b)?);
                let loss_db = wall_loss(rest.first().copied().unwrap_or("wall")).ok_or_else(|| format!("{}: a material (drywall, brick, concrete) or dB", rest[0]))?;
                self.medium_mut().walls.push(Wall { a, b, loss_db });
                Ok(format!("a wall of {loss_db} dB"))
            }
            ["interference", args @ ..] => {
                let (mut channel, mut power, mut dur) = (self.channel(), None, None);
                let mut it = args.iter();
                while let Some(a) = it.next() {
                    if let Some(v) = a.strip_prefix("chan=").or_else(|| a.strip_prefix("channel=")) { channel = v.parse().map_err(|_| format!("{v}: not a channel"))?; }
                    else if let Some(v) = a.strip_prefix("power=") { power = Some(v.trim_end_matches("dBm").parse::<f64>().map_err(|_| format!("{v}: not dBm"))?); }
                    else if *a == "for" {
                        let v = it.next().ok_or("for: how long")?;
                        let us = if let Some(ms) = v.strip_suffix("ms") { ms.parse::<f64>().map(|x| x * 1e3) } else { v.trim_end_matches('s').parse::<f64>().map(|x| x * 1e6) };
                        dur = Some(us.map_err(|_| format!("{v}: not a duration"))? as u64);
                    } else { return Err(format!("interference: {a}?")); }
                }
                let (power_dbm, d) = (power.ok_or("interference needs power=DBM")?, dur.ok_or("interference needs for DURATION")?);
                self.medium_mut().interferers.push(Interferer { channel, power_dbm, from_us: now_us, until_us: now_us + d });
                Ok(format!("interference on channel {channel} at {power_dbm} dBm for {} ms", d / 1000))
            }
            ["bss", name, args @ ..] => {
                // another BSS's traffic as busy time: `bss NAME chan=N power=DBM duty=F [burst=MS]`, `bss NAME off|on`
                let n = self.sources_named(name);
                match (args, n) {
                    (["off"], Some(i)) | (["on"], Some(i)) => { let on = args[0] == "on"; self.medium_mut().sources[i].enabled = on; return Ok(format!("{name} {}", args[0])); }
                    (_, Some(_)) => return Err(format!("{name} exists: only off and on change it")),
                    _ => {}
                }
                let (mut channel, mut power, mut duty, mut burst_ms) = (self.channel(), -65.0, 0.5, 1.5);
                for a in args {
                    let (k, v) = a.split_once('=').ok_or_else(|| format!("{a}: key=value"))?;
                    let num = |v: &str| v.trim_end_matches("dBm").trim_end_matches("ms").trim_end_matches('%').parse::<f64>().map_err(|_| format!("{a}: not a number"));
                    match k {
                        "chan" | "channel" => channel = num(v)? as u8,
                        "power" => power = num(v)?,
                        "duty" => duty = if v.ends_with('%') { num(v)? / 100.0 } else { num(v)? },
                        "burst" => burst_ms = num(v)?,
                        _ => return Err(format!("bss: {a}?")),
                    }
                }
                if !(0.0..=1.0).contains(&duty) { return Err("duty= is 0..1 or 0..100%".into()); }
                let rng = self.clock.stream(100 + self.medium.as_ref().map_or(0, |m| m.sources.len()) as u64, "interference");
                let kind = SourceKind::Bss { channel, power_dbm: power, duty, burst_us: (burst_ms * 1000.0) as u64 };
                self.medium_mut().sources.push(Source::new(name, kind, now_us, rng));
                Ok(format!("{name}: a BSS on channel {channel} at {power} dBm, busy {:.0} % in {burst_ms} ms bursts{}", duty * 100.0,
                           if power >= crate::radio::CCA_DBM { " (it holds the medium)" } else { " (below CCA: noise)" }))
            }
            ["microwave", name, args @ ..] => {
                // `microwave NAME [at X,Y] [eirp=DBM] [mains=50|60]`, `microwave NAME off|on`
                let n = self.sources_named(name);
                match (args, n) {
                    (["off"], Some(i)) | (["on"], Some(i)) => {
                        let on = args[0] == "on";
                        let m = self.medium_mut();
                        m.sources[i].enabled = on;
                        if on { m.sources[i].from_us = now_us; }
                        return Ok(format!("{name} {}", args[0]));
                    }
                    (_, Some(_)) => return Err(format!("{name} exists: only off and on change it")),
                    _ => {}
                }
                let device = self.medium_mut().device.pos(now_us);
                let (mut at, mut eirp, mut mains) = (Pos { x: device.x + 3.0, ..device }, 0.0, 50.0);
                let mut it = args.iter();
                while let Some(a) = it.next() {
                    if *a == "at" { at = point(it.next().ok_or("at X,Y")?)?; continue; }
                    let (k, v) = a.split_once('=').ok_or_else(|| format!("{a}: key=value"))?;
                    let num = |v: &str| v.trim_end_matches("dBm").trim_end_matches("Hz").parse::<f64>().map_err(|_| format!("{a}: not a number"));
                    match k { "eirp" => eirp = num(v)?, "mains" => mains = num(v)?, _ => return Err(format!("microwave: {a}?")) }
                }
                let rng = self.clock.stream(100, "interference");
                let kind = SourceKind::Microwave { at: Track::at(at), eirp_dbm: eirp, mains_hz: mains };
                let ch = self.channel();
                let m = self.medium_mut();
                m.sources.push(Source::new(name, kind, now_us, rng));
                let p = m.source_power_dbm(m.sources.last().unwrap(), ch, now_us);
                Ok(format!("{name}: a microwave oven at {},{}, {eirp} dBm EIRP, on half of each {mains} Hz cycle: {p:.0} dBm on channel {ch}", at.x, at.y))
            }
            ["coex", share] => {
                // `coex ble=P`: the share of each BLE receive window the device's radio gives BLE
                let v = share.strip_prefix("ble=").ok_or("coex ble=PERCENT")?.trim_end_matches('%');
                let p: f64 = v.parse().map_err(|_| format!("{v}: a percentage"))?;
                if !(0.0..=100.0).contains(&p) { return Err("coex ble= is 0..100".into()); }
                self.ble.coex_share = Some(p / 100.0);
                Ok(format!("BLE takes the radio for {p} % of each of its receive windows"))
            }
            ["pathloss", "tgax"] => { self.medium_mut().model = PathLoss::Tgax; Ok("TGax path loss".into()) }
            ["pathloss", "logdist", n] => { let exponent = n.parse().map_err(|_| format!("{n}: not an exponent"))?; self.medium_mut().model = PathLoss::LogDistance { exponent }; Ok(format!("log-distance path loss, exponent {exponent}")) }
            _ => Err(format!("unknown world command {cmd:?}")),
        }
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
            Some(ap) => {
                let link = match &self.medium {
                    Some(m) => {
                        let (a, d) = (ap.at.pos(self.now_us), m.device.pos(self.now_us));
                        format!(",\"rssi\":{:.0},\"snr\":{:.1},\"ap_at\":[{:.2},{:.2},{}],\"device_at\":[{:.2},{:.2},{}]", m.rssi_on_dbm(&ap.at, ap.cfg.channel, self.now_us), m.snr_db(&ap.at, ap.cfg.channel, self.now_us), a.x, a.y, a.floor, d.x, d.y, d.floor)
                    }
                    None => format!(",\"rssi\":{}", ap.cfg.rssi_dbm),
                };
                let aps: Vec<String> = (0..self.ap_count()).filter_map(|i| self.ap_ref(i)).map(|a| {
                    let rssi = self.medium.as_ref().map_or(a.cfg.rssi_dbm as f64, |m| m.rssi_on_dbm(&a.at, a.cfg.channel, self.now_us));
                    let at = a.at.pos(self.now_us);
                    format!("{{\"name\":\"{}\",\"ssid\":\"{}\",\"bssid\":\"{}\",\"channel\":{},\"on\":{},\"state\":\"{:?}\",\"rssi\":{:.0},\"at\":[{:.2},{:.2},{}]}}",
                            crate::json_escape(&a.name), crate::json_escape(&a.cfg.ssid), super::mac_str(&a.cfg.bssid), a.cfg.channel, a.enabled, a.state, rssi, at.x, at.y, at.floor)
                }).collect();
                let link = format!("{link},\"aps\":[{}]", aps.join(","));
                let rate = self.data_rate_now().map_or(String::new(), |p| format!(",\"rate_mbps\":{:.1}", super::phy::rate_100kbps(p) as f64 / 10.0));
                let link = if self.ble.peers.is_empty() { link } else { format!("{link},\"ble\":{}", self.ble.host_state(self.medium.as_ref(), self.now_us)) };
                format!("\"ssid\":\"{}\",\"channel\":{},\"secured\":{},\"internet\":{},\"profile\":\"{}\"{link}{rate},\"report\":\"{}\"", crate::json_escape(&ap.cfg.ssid), ap.cfg.channel, ap.cfg.psk.is_some(),
                        self.net().is_some(), ap.cfg.profile.name, crate::json_escape(&report))
            }
            None => "\"ssid\":null".to_string(),
        }
    }
    /// The end-of-run lines, one per line without a final newline: what the station sent and
    /// received, what the access point saw, and what the network behind it answered. Empty when
    /// the station never used the radio and there is no network.
    pub fn report(&self) -> String {
        let mut lines = Vec::new();
        if self.tx_frames + self.rx_frames > 0 { lines.push(format!("[emu] wifi: {} frames sent by the station, {} received ({} dropped: no descriptor){}", self.tx_frames, self.rx_frames, self.rx_dropped, self.ap.as_ref().map_or(String::new(), |ap| format!("; AP: {} beacons, {} probe responses, {} data frames from the station, state {:?}", ap.stats.0, ap.stats.1, ap.stats.2, ap.state)))); }
        let a = &self.stats;
        if a.coex_lost > 0 { lines.push(format!("[emu] air: {} PPDUs lost while the radio listened for BLE", a.coex_lost)); }
        if !self.sta_rates.is_empty() { lines.push(format!("[emu] air: the station's data frames by rate (Mbit/s): {}", self.sta_rates.iter().rev().map(|(r, n)| format!("{:.1}: {n}", *r as f64 / 10.0)).collect::<Vec<_>>().join(", "))); }
        if !self.ap_rates.is_empty() { lines.push(format!("[emu] air: the access point's data MPDUs delivered by rate (Mbit/s): {}", self.ap_rates.iter().rev().map(|(r, n)| format!("{:.1}: {n}", *r as f64 / 10.0)).collect::<Vec<_>>().join(", "))); }
        if a.ampdus + a.retries + a.bars + a.queue_drops + a.aqm_drops > 0 {
            let window = self.ap.as_ref().map_or(String::new(), |ap| match (ap.ba, ap.tx_window()) {
                (super::BaState::Active(w), Some((t, _))) if t != w => format!("; block-ack window {t} (the station's {w})"),
                (super::BaState::Active(w), _) => format!("; block-ack window {w}"),
                _ => String::new(),
            });
            let rate = self.data_rate_now().map_or(String::new(), |p| format!("; data at {:.1} Mbit/s", super::phy::rate_100kbps(p) as f64 / 10.0));
            lines.push(format!("[emu] air ({}): {} A-MPDUs carrying {} MPDUs, {} frames sent again, {} given up, {} without a block-ack, {} BlockAckReqs, {} dropped in a full queue, {} by its AQM{}{}",
                               self.profile().name, a.ampdus, a.ampdu_mpdus, a.retries, a.given_up, a.missing_ba, a.bars, a.queue_drops, a.aqm_drops, window, rate));
        }
        if let Some(n) = &self.net { lines.push(format!("[emu] net: {} DHCP leases, {} ARP replies, {} DNS answers, {} NTP answers, {} TCP refused, {} pings, {} frames ignored", n.dhcp_acks, n.arp_replies, n.dns_answers, n.ntp_answers, n.tcp_rejects, n.pings, n.unhandled));
            if let Some(p) = &n.pinger { lines.push(format!("[emu] net: {}", p.summary())); }
            if let Some(t) = &n.nat { lines.push(format!("[emu] nat: {} TCP connections ({} failed), {} UDP flows ({} evicted, {} send errors), {} bytes out, {} bytes in", t.tcp_opened, t.tcp_refused, t.udp_flows, t.udp_evicted, t.udp_send_errors, t.bytes_to_host, t.bytes_to_guest)); } }
        lines.join("\n")
    }
}

/// The frames of the captured air (`capture`): those the access point and the station send, and
/// the control frames the model knows only as outcomes and airtime.
impl Station {
    fn air_info(at_us: u64, dir: Direction, phy: Phy, channel: u8, rssi_dbm: i8, noise_dbm: i8) -> WifiFrame { WifiFrame { at_us, dir, phy, channel, rssi_dbm, noise_dbm, ampdu: None } }
    /// The RSSI and noise of the link to access point `i` at `at_us`.
    fn link_level(&self, i: usize, channel: u8, at_us: u64) -> (i8, i8) {
        let Some(ap) = self.ap_ref(i) else { return (0, NOISE_FLOOR_DBM) };
        match &self.medium {
            Some(m) => (m.rssi_on_dbm(&ap.at, channel, at_us).round().clamp(-127.0, 0.0) as i8, m.noise_dbm(channel, at_us).round().clamp(-127.0, 0.0) as i8),
            None => (ap.cfg.rssi_dbm, NOISE_FLOOR_DBM),
        }
    }
    /// An ACK or a CTS to `ra` (IEEE 802.11-2020 9.3.1.3, 9.3.1.4).
    fn response(kind: u8, ra: &[u8]) -> Vec<u8> { let mut f = vec![kind, 0, 0, 0]; f.extend_from_slice(ra); f }
    /// A PPDU of the access point's, the RTS and the station's CTS before it.
    fn capture_ppdu(&self, p: &OnAir, channel: u8, rssi: i8, noise: i8) {
        let Some(ap) = self.ap_ref(p.from) else { return };
        if let (Some(r), Some(ra)) = (p.rts, p.mpdus[0].get(4..10)) {
            let cts_us = p.start_us - super::phy::SIFS_US - airtime_us(r, ACK_BYTES);
            let mut rts = Self::response(0xb4, ra);
            rts.extend_from_slice(&ap.cfg.bssid);
            capture::wifi(Self::air_info(cts_us - super::phy::SIFS_US - airtime_us(r, RTS_BYTES), Direction::ToDevice, r, channel, rssi, noise), &rts, None);
            capture::wifi(Self::air_info(cts_us, Direction::FromDevice, r, channel, rssi, noise), &Self::response(0xc4, &ap.cfg.bssid), None);
        }
        for (i, m) in p.mpdus.iter().enumerate() {
            let ampdu = (p.mpdus.len() > 1).then_some((p.id as u32, i + 1 == p.mpdus.len()));
            capture::wifi(WifiFrame { ampdu, ..Self::air_info(p.start_us, Direction::ToDevice, p.phy, channel, rssi, noise) }, m, ap.air_key(m));
        }
    }
    /// The station's ACK or BlockAck a SIFS after the PPDU, before the queue forgets it.
    fn capture_response(&self, kind: &Kind, accepted: u64, end_us: u64, phy: Phy) {
        let from = if matches!(kind, Kind::Single { .. }) { self.retry_from } else { 0 };
        let Some(ap) = self.ap_ref(from).filter(|_| accepted != 0) else { return };
        let block_ack = |ssn: u16, bitmap: u64| {
            let mut f = Self::response(0x94, &ap.cfg.bssid);
            f.extend_from_slice(&ap.sta);
            f.extend_from_slice(&0x0004u16.to_le_bytes());                     // compressed bitmap, TID 0
            f.extend_from_slice(&(ssn << 4).to_le_bytes());
            f.extend_from_slice(&bitmap.to_le_bytes());
            f
        };
        let f = match kind {
            Kind::Single { unicast: false, .. } => return,
            Kind::Bar { ssn } => block_ack(*ssn, 0),
            Kind::Queue { n, .. } if *n > 1 => {
                let seqs: Vec<u16> = self.txq.iter().take(*n).filter_map(|m| m.seq).collect();
                let Some(&first) = seqs.first() else { return };
                let bitmap = seqs.iter().enumerate().filter(|(i, _)| accepted & (1 << i) != 0).fold(0u64, |b, (_, s)| b | 1u64.checked_shl((s.wrapping_sub(first) & 0xfff) as u32).unwrap_or(0));
                block_ack(first, bitmap)
            }
            _ => Self::response(0xd4, &ap.cfg.bssid),
        };
        let channel = ap.cfg.channel;
        let (rssi, noise) = self.link_level(from, channel, end_us);
        capture::wifi(Self::air_info(end_us + super::phy::SIFS_US, Direction::FromDevice, super::phy::response_phy(phy), channel, rssi, noise), &f, None);
    }
    /// A try of the station's, and the access point's ACK when it got it.
    #[allow(clippy::too_many_arguments)]
    fn capture_station_frame(&self, frame: &[u8], phy: Phy, channel: u8, start_us: u64, end_us: u64, target: Option<usize>, acked: bool) {
        let (rssi, noise) = self.link_level(target.unwrap_or(0), channel, end_us);
        let key = target.and_then(|i| self.ap_ref(i)).and_then(|ap| ap.wpa.tk.as_ref());
        let mut frame = frame.to_vec();
        // the MAC writes the Duration of a unicast frame (a PS-Poll has the AID there)
        if target.is_some() && frame.len() >= 24 { frame[2..4].copy_from_slice(&(ack_us(phy) as u16).to_le_bytes()); }
        capture::wifi(Self::air_info(start_us, Direction::FromDevice, phy, channel, rssi, noise), &frame, key);
        if let (true, Some(ta)) = (acked, frame.get(10..16)) {
            capture::wifi(Self::air_info(end_us + super::phy::SIFS_US, Direction::ToDevice, super::phy::response_phy(phy), channel, rssi, noise), &Self::response(0xd4, ta), None);
        }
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
            (None, Some(ap)) => {
                let timer = self.others.iter().filter(|o| o.enabled).map(VirtualAp::timer_us).fold(ap.timer_us(), u64::min);
                Some(self.medium_free_us.max(self.backlog().map_or(timer, |t| t.min(timer))))
            }
            (None, None) => None,
        };
        match (rx, net) { (Some(a), Some(b)) => Some(a.min(b)), (a, b) => a.or(b) }
    }

    fn rx_due(&mut self, now_us: u64, rx: &RxView) -> Option<Ppdu> {
        self.schedule(now_us, rx);
        if self.on_air.as_ref().is_none_or(|p| now_us < p.end_us) { return None; }
        let p = self.on_air.take()?;
        self.last_rx_us = p.end_us;
        self.now_us = now_us;
        let (channel, track, fixed_rssi) = self.ap_ref(p.from).map_or((1, crate::radio::Track::at_origin(), -40), |ap| (ap.cfg.channel, ap.at, ap.cfg.rssi_dbm));
        // the fixed link: the configured RSSI over the noise floor; the medium: what the path
        // loss from the sending access point leaves of its power, and each MPDU arrives or not
        // each MPDU ends where the bytes after it (with their delimiters) start
        let lens: Vec<usize> = p.mpdus.iter().map(|m| m.len() + 4 + if p.mpdus.len() > 1 { 4 } else { 0 }).collect();
        let total = super::phy::airtime_us(p.phy, lens.iter().sum());
        let start_us = p.end_us.saturating_sub(total);
        let mpdu_end = |i: usize| p.end_us.saturating_sub(super::phy::airtime_us(p.phy, lens[i + 1..].iter().sum()).saturating_sub(super::phy::airtime_us(p.phy, 0)));
        let (rssi_dbm, noise_dbm, mut arrived) = match &mut self.medium {
            Some(m) => {
                let arrived: Vec<usize> = (0..p.mpdus.len()).filter(|&i| m.arrives(&track, p.phy, channel, p.mpdus[i].len() + 4, mpdu_end(i))).collect();
                (m.rssi_on_dbm(&track, channel, p.end_us).round().clamp(-127.0, 0.0) as i8, m.noise_dbm(channel, p.end_us).round().clamp(-127.0, 0.0) as i8, arrived)
            }
            None => (fixed_rssi, NOISE_FLOOR_DBM, (0..p.mpdus.len()).collect()),
        };
        // coexistence: while the device's radio listens for BLE, the PPDU is not received; the
        // arbiter wakes WiFi for its access point's beacons at the TBTT (**guess**: their
        // reception outranks a BLE scan, ESP-IDF's `coex_pti_get` table is not modelled)
        let beacon = p.mpdus.first().is_some_and(|f| f.first() == Some(&0x80));
        if !arrived.is_empty() && !beacon && self.ble.radio_busy(start_us, p.end_us) {
            if self.log_air { eprintln!("[air] {} us: a PPDU lost to BLE coexistence", p.end_us); }
            self.stats.coex_lost += 1;
            arrived.clear();
        }
        if capture::on() { self.capture_ppdu(&p, channel, rssi_dbm, noise_dbm); }
        let ampdu = (p.mpdus.len() > 1).then_some((p.mpdus.len() as u8, 0));
        let meta = RxMeta { rssi_dbm, noise_dbm, phy: p.phy, ampdu, channel, secondary: 0, timestamp_us: p.end_us };
        // a single frame that fails goes again first
        if let (Kind::Single { tries, unicast: true }, Some(f)) = (&p.kind, p.mpdus.first()) { self.retry = Some((f.clone(), *tries)); self.retry_from = p.from; }
        self.delivered = Some((p.id, p.kind.clone(), p.end_us, p.phy));
        if arrived.is_empty() {
            // nothing reached the station: no ACK, no block-ack
            self.arrived.clear();
            self.rx_result(p.id, 0, now_us);
            return None;
        }
        let mpdus = arrived.iter().map(|&i| p.mpdus[i].clone()).collect();
        self.arrived = arrived;
        Some(Ppdu { id: p.id, mpdus, meta })
    }

    fn rx_result(&mut self, ppdu: PpduId, accepted: u64, _now_us: u64) {
        let Some((id, kind, end, phy)) = self.delivered.take() else { return };
        if id != ppdu { return; }
        // the adapter's bitmap counts the MPDUs that arrived; back to their places in the PPDU
        let arrived = std::mem::take(&mut self.arrived);
        let accepted = arrived.iter().enumerate().filter(|(k, _)| accepted & (1 << k) != 0).fold(0u64, |a, (_, &i)| a | 1 << i);
        // a frame that arrived, or ran out of tries, does not go again
        let max_tries = self.profile().single_tries();
        if let Kind::Single { tries, .. } = kind { if accepted & 1 != 0 || tries + 1 >= max_tries { self.retry = None; } else if let Some(r) = &mut self.retry { r.1 = tries + 1; } }
        if capture::on() { self.capture_response(&kind, accepted, end, phy); }
        self.settle(kind, accepted, end, phy);
    }

    /// The station's frame goes on the air once the medium is idle (after AIFS and a backoff), the
    /// access point hears it at its end and acknowledges a unicast frame; what it passes on as data
    /// goes to the network or the relay. On the fixed link every frame arrives; on the medium the
    /// access point receives it by its PER at the same path loss, and an unacknowledged unicast
    /// frame is tried again, `STA_TRIES` times in all (**guess**: the blob's `lmac` retry limit is
    /// not known), each after an ACK timeout and a backoff.
    fn station_tx(&mut self, frame: &[u8], tx: TxVector, now_us: u64) -> TxOutcome {
        self.tx_frames += 1;
        self.now_us = now_us;
        self.note_wifi_radio(now_us);
        // where the adapter did not decode the PLCP words: taken to be the link's rate for unicast
        // data and the lowest basic rate for the rest (**guess**)
        let phy = tx.phy.unwrap_or_else(|| self.ap_phy(frame));
        let unicast = frame.len() >= 5 && frame[4] & 1 == 0;
        if unicast && frame.len() >= 24 && frame[0] & 0x0c == 0x08 {
            let r = super::phy::rate_100kbps(phy);
            if self.log_air && self.last_sta_rate != Some(r) { eprintln!("[air] {now_us} us: the station sends data at {:.1} Mbit/s", r as f64 / 10.0); }
            self.last_sta_rate = Some(r);
            *self.sta_rates.entry(r).or_default() += 1;
        }
        // where the radio is: a probe request names its channel (DS parameter set); a frame to an
        // access point is on that access point's channel
        let addr1: Option<[u8; 6]> = frame.get(4..10).and_then(|a| a.try_into().ok());
        let target = (0..self.ap_count()).find(|&i| self.ap_ref(i).is_some_and(|ap| Some(ap.cfg.bssid) == addr1));
        if frame.len() >= 24 && frame[0] == 0x40 { if let Some((_, d)) = super::ies(frame, 24).into_iter().find(|(id, d)| *id == 3 && d.len() == 1) { self.tuned = Some(d[0]); } }
        else if let Some(i) = target { self.tuned = self.ap_ref(i).map(|ap| ap.cfg.channel); }
        let (channel, track) = match target.and_then(|i| self.ap_ref(i)) { Some(ap) => (ap.cfg.channel, ap.at), None => (self.tuned.unwrap_or(self.channel()), self.ap.as_ref().map_or(crate::radio::Track::at_origin(), |ap| ap.at)) };
        let target_on = target.and_then(|i| self.ap_ref(i)).is_some_and(|ap| ap.enabled);
        let mut at = now_us;
        let mut cw = CW_MIN;
        let mut tries = 0;
        let (end, arrived) = loop {
            tries += 1;
            let start = at.max(self.medium_free_us + aifs_us(STA_AIFSN) + Self::backoff_us(&mut self.sta_backoff, cw));
            let start = start.max(self.busy_until(start));
            let end = start + airtime_us(phy, frame.len() + 4);
            let ok = target_on && self.medium.as_mut().is_none_or(|m| m.arrives(&track, phy, channel, frame.len() + 4, end)) || !unicast;
            if capture::on() { self.capture_station_frame(frame, phy, channel, start, end, target, unicast && ok); }
            self.medium_free_us = end + if unicast && ok { ack_us(phy) } else if unicast { super::phy::SIFS_US + SLOT_US + 25 } else { 0 };
            // a MAC whose transmit vector the chip decoded tries once and reports the outcome: its
            // library retries itself (`lmacProcessAckTimeout` -> `lmacProcessShortRetryFail` /
            // `lmacProcessLongRetryFail` -> `lmacRetryTxFrame` in libpp), choosing the rate again
            let limit = if tx.phy.is_some() { 1 } else { STA_TRIES };
            if ok || !unicast || tries >= limit { break (end, ok); }
            at = self.medium_free_us;
            cw = (2 * cw + 1).min(1023);
        };
        // the ACK comes back from the access point a SIFS after the frame, over the same path
        let ack_snr_db = (arrived && unicast).then(|| match &self.medium {
            Some(m) => m.snr_db(&track, channel, end).round().clamp(0.0, 126.0) as u8,
            None => (target.and_then(|i| self.ap_ref(i)).map_or(-40, |ap| ap.cfg.rssi_dbm) as i32 - NOISE_FLOOR_DBM as i32).clamp(0, 126) as u8,
        });
        let done = TxOutcome { acked: arrived, done_at_us: self.medium_free_us, ack_snr_db };
        if !unicast {
            // a group frame (a probe request): every access point on the channel that receives it
            for i in 0..self.ap_count() {
                let Some(ap) = self.ap_ref(i) else { continue };
                if !ap.enabled || ap.cfg.channel != channel { continue; }
                let t = ap.at;
                if self.medium.as_mut().is_none_or(|m| m.arrives(&t, phy, channel, frame.len() + 4, end)) {
                    if let Some(eth) = self.deliver_to_ap(i, frame, end).and_then(|d| data_to_eth(&d)) { self.eth_tx.push(eth); }
                }
            }
            return done;
        }
        if !arrived { return done; }
        let Some(i) = target else { return done };
        if i == 0 && frame.len() >= 16 {
            let (ty, st) = ((frame[0] >> 2) & 3, frame[0] >> 4);
            if ty == 1 && st == 10 {
                // PS-Poll: one buffered frame
                self.ps_polls = (self.ps_polls + 1).min(PS_BUFFER as u32);
                if self.log_air { eprintln!("[air] {end} us: PS-Poll"); }
            } else if ty != 1 && frame.len() >= 24 {
                // the Power Management bit of a frame the access point acknowledged (11.2.3.2)
                let pm = frame[1] & 0x10 != 0;
                if pm != self.sta_ps {
                    self.sta_ps = pm;
                    if !pm { self.ps_polls = 0; }
                    if self.log_air { eprintln!("[air] {end} us: the station {}", if pm { "dozes" } else { "is awake" }); }
                    self.note_wifi_radio(end);
                }
            }
        }
        let Some(eth) = self.deliver_to_ap(i, frame, end).and_then(|data| data_to_eth(&data)) else { return done };
        if !self.relay || (eth.len() <= RELAY_FRAME_MAX && self.eth_tx.len() < RELAY_QUEUE) { self.eth_tx.push(eth); } else { self.tx_dropped += 1; }
        done
    }

    /// The chip's adapter read the channel off its radio's registers (the C5): it replaces the
    /// guess from the station's frames.
    fn tuned(&mut self, channel: u8, _rx_on: bool) { self.tuned = Some(channel); }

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
use super::super::profile::BaWindow;
use crate::wifi::config_for_tests as config;
use crate::wifi::phy::{ack_us, aifs_us, airtime_us, SLOT_US};

const FREE: RxView = RxView { free_descriptors: 8, free_bytes: 8 * 1600, paced: true };
const BUSY: RxView = RxView { free_descriptors: 0, free_bytes: 0, paced: true };

/// `rx_due` has nothing and changes nothing before `next_event_us`.
fn nothing_due(l: &Station, t: u64) -> bool { l.next_event_us().is_none_or(|e| t < e) }

/// What `rx_due` may change: the access point's timers, queue and counts, and the link's queues,
/// pacing and medium.
fn link_state(l: &Station) -> (u64, usize, (u64, u64, u64), u16, usize, u64, u64, bool) {
    let ap = l.ap().unwrap();
    (ap.next_beacon_us, ap.queue.len(), ap.stats, ap.seq, l.eth_rx.len(), l.last_rx_us, l.medium_free_us, l.on_air.is_some())
}

/// Data held for a dozing station is no event until the station asks for it, and a station that
/// comes again finds none of what waited for it before.
#[test]
fn held_data_waits_without_events_and_goes_with_the_station() {
    let mut l = Station::default();
    l.attach(Some(VirtualAp::new(config(), false)), None);
    let sta = [2, 3, 4, 5, 6, 7];
    { let ap = l.ap_mut().unwrap(); ap.state = super::super::StaState::Associated; ap.sta = sta; }
    l.sta_ps = true;
    let mut data = vec![0x08, 2, 0, 0]; data.extend_from_slice(&sta); data.resize(60, 0);
    l.ap_mut().unwrap().queue.push(AirFrame { at_us: 0, frame: data });
    assert_eq!(l.next_event_us(), Some(100_000), "the next beacon");
    l.ps_polls = 1;
    assert_eq!(l.next_event_us(), Some(0));
    l.ps_polls = 0;
    let mut auth = vec![0xb0, 0, 0, 0]; auth.extend_from_slice(&config().bssid); auth.extend_from_slice(&sta); auth.extend_from_slice(&config().bssid);
    auth.extend_from_slice(&[0, 0, 0, 0, 1, 0, 0, 0]);
    l.station_tx(&auth, TxVector::default(), 1_000);
    assert_eq!(l.ap().unwrap().queue.iter().map(|a| a.frame[0]).collect::<Vec<_>>(), [0xb0], "only the answer waits");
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
    assert_eq!(out, TxOutcome { acked: true, done_at_us: 10_000 + air + ack_us(Phy::Ofdm { mbps: 54 }), ack_snr_db: Some((config().rssi_dbm as i32 - NOISE_FLOOR_DBM as i32) as u8) });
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

/// A link to an HT station with a block-ack agreement of `window`, which bounds the access
/// point's A-MPDUs, and `n` full-size frames from the network for it.
fn aggregating_link(window: u16, n: usize) -> Station {
    let mut l = Station::default();
    let mut ap = VirtualAp::new(config(), false);
    ap.next_beacon_us = u64::MAX;
    ap.state = super::super::StaState::Associated;
    ap.sta = [2, 3, 4, 5, 6, 7];
    ap.sta_qos = true;
    ap.sta_ampdu_max = Some(65_535);
    ap.sta_caps = StaCaps::HT;
    ap.ba = super::super::BaState::Active(window);
    ap.cfg.profile.rate_control = RateControl::Fixed;
    ap.cfg.profile.ba_window = BaWindow::Recipient;
    l.attach(Some(ap), None);
    for i in 0..n {
        let mut e = vec![2, 3, 4, 5, 6, 7, 2, 0x53, 0x49, 0x4d, 0, 2, 0x08, 0x00];
        e.resize(14 + 1486, i as u8);
        l.eth_rx.push(e);
    }
    l
}

/// One PPDU as the synthetic station saw it: its end, the sequence numbers of its MPDUs (None for
/// a BlockAckReq, with its starting sequence number), and the bitmap it answered.
#[derive(Debug)]
struct Seen { end_us: u64, seqs: Vec<u16>, bar: Option<u16>, accepted: u64 }

/// Run the air for a station that takes nothing between `hold.0` and `hold.1` µs and at most
/// `room` MPDUs of a PPDU otherwise, until the queue is empty or `until` µs.
fn run_station(l: &mut Station, hold: (u64, u64), room: u32, until: u64) -> Vec<Seen> {
    let mut seen = Vec::new();
    let mut t = 0;
    while t < until && (l.backlog().is_some() || l.on_air.is_some()) {
        let held = (hold.0..hold.1).contains(&t);
        let view = RxView { free_descriptors: if held { 0 } else { room }, free_bytes: 0, paced: false };
        if !nothing_due(l, t) {
            if let Some(p) = l.rx_due(t, &view) {
                let accepted = if held { 0 } else { (1u64 << p.mpdus.len().min(room as usize)) - 1 };
                let bar = (p.mpdus[0][0] == 0x84).then(|| u16::from_le_bytes([p.mpdus[0][18], p.mpdus[0][19]]) >> 4);
                let seqs = if bar.is_some() { Vec::new() } else { p.mpdus.iter().map(|f| u16::from_le_bytes([f[22], f[23]]) >> 4).collect() };
                seen.push(Seen { end_us: p.meta.timestamp_us, seqs, bar, accepted });
                l.rx_result(p.id, accepted, t);
            }
        }
        t = l.next_event_us().map_or(t + 1, |e| e.max(t + 1));
    }
    seen
}

#[test]
fn the_access_point_aggregates_up_to_the_window_and_the_station_takes_it_all() {
    let mut l = aggregating_link(6, 20);
    let seen = run_station(&mut l, (0, 0), 64, 1_000_000);
    assert_eq!(seen.iter().map(|s| s.seqs.len()).collect::<Vec<_>>(), [6, 6, 6, 2], "A-MPDUs of the window's size");
    assert_eq!(seen.iter().flat_map(|s| s.seqs.clone()).collect::<Vec<_>>(), (0..20).collect::<Vec<u16>>());
    assert_eq!((l.stats.ampdus, l.stats.ampdu_mpdus, l.stats.retries, l.stats.given_up), (4, 20, 0, 0));
    // an A-MPDU of six 1538-byte MPDUs at MCS 7: 36 + 4 × ceil((16 + 8 × 9238 + 6) / 260) + 6 µs
    let first = &seen[0];
    assert!(first.end_us >= airtime_us(Phy::Ht { mcs: 7, sgi: false, bw40: false }, 9238));
}

#[test]
fn ath9k_sizes_its_window_from_the_a_mpdu_exponent_not_the_buffer_size() {
    // the station answered the ADDBA request with 6 and takes A-MPDUs of 64 kB (exponent 3):
    // ath9k's window is 8 << 3 = 64 and an A-MPDU at most half of it, within 4 ms at the rate
    let mut l = aggregating_link(6, 200);
    l.ap.as_mut().unwrap().cfg.profile.ba_window = BaWindow::AmpduExponent;
    assert_eq!(l.ap().unwrap().tx_window(), Some((64, 32)));
    l.ap.as_mut().unwrap().sta_ampdu_max = Some(8191);
    assert_eq!(l.ap().unwrap().tx_window(), Some((8, 4)), "exponent 0: 8 and 4");
    l.ap.as_mut().unwrap().sta_ampdu_max = Some(65_535);
    let seen = run_station(&mut l, (0, 0), 64, 1_000_000);
    let longest = seen.iter().map(|s| s.seqs.len()).max().unwrap();
    assert!(longest > 6 && longest <= 32, "{longest} subframes");
    assert!(seen.iter().all(|s| s.seqs.len() == longest || s.seqs.len() < longest), "{seen:?}");
    assert_eq!(seen.iter().flat_map(|s| s.seqs.clone()).collect::<Vec<_>>(), (0..200).collect::<Vec<u16>>());
    // and a partly taken A-MPDU goes on from its oldest unacknowledged subframe, within 64
    let mut l = aggregating_link(6, 100);
    l.ap.as_mut().unwrap().cfg.profile.ba_window = BaWindow::AmpduExponent;
    let seen = run_station(&mut l, (0, 0), 2, 1_000_000);
    assert_eq!(seen[0].accepted, 0b11);
    assert_eq!(seen[1].seqs[0], 2);
    // (CoDel drops what waited too long: 2 a PPDU drain the queue slowly)
    assert!(l.txq.is_empty() && l.rx_frames() + l.stats.aqm_drops == 100 && l.stats.given_up == 0, "{} left, {} taken, {} given up", l.txq.len(), l.rx_frames(), l.stats.given_up);
}

#[test]
fn minstrels_fallback_entries_go_behind_rts_and_cts_at_1_mbit() {
    // the same run with and without the RTS flag of the fallback entries: the same backoffs, and
    // every try after the first entry's 676 µs later (RTS 352 µs, SIFS, CTS 304 µs, SIFS)
    let ends = |rts: bool| {
        let mut l = aggregating_link(6, 12);
        l.ap.as_mut().unwrap().cfg.profile = super::super::profile::OPENWRT_ATH9K;
        l.ap.as_mut().unwrap().cfg.profile.rts_on_fallback = rts;
        let seen = run_station(&mut l, (0, 1_000_000), 64, 300_000);
        seen.iter().filter(|s| s.seqs.first() == Some(&0)).map(|s| s.end_us).take(8).collect::<Vec<u64>>()
    };
    let (with, without) = (ends(true), ends(false));
    assert_eq!(with.len(), 8);
    let extra: Vec<u64> = with.iter().zip(&without).map(|(a, b)| a - b).collect();
    assert!(extra.windows(2).all(|w| w[1] == w[0] || w[1] == w[0] + 676), "{extra:?}");
    assert!(extra[7] >= 5 * 676, "{extra:?}");
}

#[test]
fn mediatek_protects_every_a_mpdu_try_with_rts_and_cts() {
    // the Keenetic's MAC sends an RTS before every PPDU of 2 MPDUs or more, the first try and
    // the retries alike, and none before a single MPDU
    let ends = |rts: Option<Phy>, hold: (u64, u64)| {
        let mut l = aggregating_link(6, 25);
        let p = &mut l.ap.as_mut().unwrap().cfg.profile;
        *p = super::super::profile::KEENETIC_KN1011;
        p.rate_control = RateControl::Fixed;
        p.rts_ampdu = rts;
        let seen = run_station(&mut l, hold, 64, 300_000);
        seen.iter().filter(|s| !s.seqs.is_empty()).map(|s| (s.end_us, s.seqs.len())).take(10).collect::<Vec<_>>()
    };
    let ofdm12 = Phy::Ofdm { mbps: 12 };
    assert_eq!(super::super::profile::KEENETIC_KN1011.rts_ampdu, Some(ofdm12));
    let exchange = airtime_us(ofdm12, RTS_BYTES) + super::super::phy::SIFS_US + airtime_us(ofdm12, ACK_BYTES) + super::super::phy::SIFS_US;
    // a clean run (A-MPDUs of 6 and a single frame at the end) and a held ring (tries of the
    // first A-MPDU): the same backoffs, each A-MPDU try one exchange later
    for hold in [(0, 0), (0, 1_000_000)] {
        let (with, without) = (ends(Some(ofdm12), hold), ends(None, hold));
        assert_eq!(with.len(), without.len());
        let mut extra = 0;
        for ((a, n), (b, _)) in with.iter().zip(&without) {
            if *n > 1 { extra += exchange; }
            assert_eq!(a - b, extra, "{with:?} {without:?}");
        }
        assert!(with.iter().filter(|w| w.1 > 1).count() >= 4, "{with:?}");
        if hold.1 == 0 { assert_eq!(with.last().map(|w| w.1), Some(1), "a single frame goes without"); }
    }
}

#[test]
fn a_full_ring_takes_part_of_an_a_mpdu_and_the_rest_goes_again_from_the_window_start() {
    let mut l = aggregating_link(6, 12);
    let seen = run_station(&mut l, (0, 0), 2, 1_000_000);
    assert_eq!(seen[0].seqs, [0, 1, 2, 3, 4, 5]);
    assert_eq!(seen[0].accepted, 0b11, "a partial block-ack (a guess)");
    assert_eq!(seen[1].seqs, [2, 3, 4, 5, 6, 7], "the window starts at the oldest unacknowledged");
    assert_eq!(l.stats.given_up, 0);
    assert!(l.txq.is_empty() && l.rx_frames() == 12);
}

#[test]
fn a_hold_within_the_retry_budget_loses_nothing() {
    // the ring is full for 5 ms: every A-MPDU in it goes unanswered and is sent again
    let mut l = aggregating_link(6, 24);
    let seen = run_station(&mut l, (100, 5_100), 64, 2_000_000);
    let unanswered = seen.iter().filter(|s| s.accepted == 0).count();
    assert!(unanswered >= 2, "{seen:?}");
    assert_eq!((l.stats.given_up, l.stats.bars), (0, 0));
    assert_eq!(l.stats.missing_ba as usize, unanswered);
    assert_eq!(l.rx_frames(), 24, "every MPDU arrived");
}

#[test]
fn a_long_hold_gives_subframes_up_after_30_tries_and_moves_the_window_with_a_block_ack_req() {
    let mut l = aggregating_link(6, 12);
    let seen = run_station(&mut l, (0, 400_000), 64, 2_000_000);
    // the first A-MPDU goes in series of 10 tries until its subframes have SUBFRAME_TRIES
    // retries before a series (ath9k checks before it adds): four series, 40 tries
    let tries_of_first: Vec<&Seen> = seen.iter().filter(|s| s.seqs.first() == Some(&0)).collect();
    assert_eq!(tries_of_first.len(), (SUBFRAME_TRIES as usize).div_ceil(10) * 10 + 10);
    assert!(tries_of_first.iter().all(|s| s.accepted == 0));
    // then a BlockAckReq moves the station's window past what was given up
    let bar = seen.iter().position(|s| s.bar.is_some()).expect("a BlockAckReq");
    assert_eq!(seen[bar].bar, Some(6));
    assert!(seen[bar].end_us > tries_of_first.last().unwrap().end_us);
    // the contention window grew to CWmax: 40 tries of a 9 kB A-MPDU take tens of ms, not hundreds
    let span = tries_of_first.last().unwrap().end_us - tries_of_first[0].end_us;
    eprintln!("40 tries of the first A-MPDU over {span} µs; BlockAckReq at {} µs", seen[bar].end_us);
    assert!((25_000..80_000).contains(&span), "{span} µs for 40 tries");
    // the held ring answers no BlockAckReq either: each is dropped after the single-frame budget
    // and kept for the next acknowledged frame, which never comes here (mac80211's
    // `failed_bar_ssn`)
    assert!(l.stats.given_up >= 6 && l.stats.bars == 0);
    assert_eq!((l.bar, l.bar_pending), (None, Some(12)));
}

#[test]
fn a_block_ack_req_that_fails_lets_the_data_go_on_and_goes_again_after_an_acknowledged_frame() {
    // ath9k through mac80211: a BlockAckReq goes with the single-frame budget (`max_rate_tries`
    // 10); once that is used up the data goes on, and the BlockAckReq is sent again after the
    // next acknowledged frame (`ieee80211_check_pending_bar`, status.c)
    let mut l = aggregating_link(6, 30);
    let hold_end = 150_000;
    let seen = run_station(&mut l, (0, hold_end), 64, 2_000_000);
    let bar6: Vec<&Seen> = seen.iter().filter(|s| s.bar == Some(6)).collect();
    let in_hold = bar6.iter().filter(|s| s.end_us < hold_end).count();
    assert_eq!(in_hold, 10, "{seen:?}");
    let dropped_at = bar6[9].end_us;
    assert!(seen.iter().any(|s| s.seqs.first() == Some(&6) && (dropped_at..hold_end).contains(&s.end_us)), "the next A-MPDU goes in the hold");
    // after the hold: data is acknowledged first, then the pending BlockAckReq (the newest one)
    let first_acked = seen.iter().position(|s| s.end_us >= hold_end && s.accepted != 0 && !s.seqs.is_empty()).expect("data after the hold");
    let next_bar = seen.iter().position(|s| s.end_us >= hold_end && s.bar.is_some()).expect("a BlockAckReq after the hold");
    assert!(next_bar > first_acked && seen[next_bar].accepted != 0, "{:?}", &seen[first_acked..=next_bar]);
    assert_eq!(l.stats.bars, 1);
    assert!(l.txq.is_empty() && l.bar.is_none() && l.bar_pending.is_none());
}

#[test]
fn a_block_ack_req_names_the_window_start() {
    let l = aggregating_link(6, 0);
    let f = l.ap().unwrap().block_ack_req(0x123);
    assert_eq!(f.len(), 20);
    assert_eq!(&f[..2], &[0x84, 0x00], "control, BlockAckReq");
    assert_eq!(&f[4..10], &[2, 3, 4, 5, 6, 7]);
    assert_eq!(u16::from_le_bytes([f[16], f[17]]), 0x0004, "compressed bitmap, TID 0");
    assert_eq!(u16::from_le_bytes([f[18], f[19]]), 0x123 << 4);
}

/// What a run of `run_station` looked like: the rate of each PPDU of data over time.
fn rates_seen(l: &mut Station, hold: (u64, u64), until: u64) -> Vec<(u64, u32, bool)> {
    let mut out = Vec::new();
    let mut t = 0;
    while t < until && (l.backlog().is_some() || l.on_air.is_some()) {
        let held = (hold.0..hold.1).contains(&t);
        let view = RxView { free_descriptors: if held { 0 } else { 64 }, free_bytes: 0, paced: false };
        if !nothing_due(l, t) {
            if let Some(p) = l.rx_due(t, &view) {
                let accepted = if held { 0 } else { (1u64 << p.mpdus.len()) - 1 };
                if p.mpdus[0][0] == 0x88 { out.push((p.meta.timestamp_us, super::super::phy::rate_100kbps(p.meta.phy), accepted != 0)); }
                l.rx_result(p.id, accepted, t);
            }
        }
        t = l.next_event_us().map_or(t + 1, |e| e.max(t + 1));
    }
    out
}

#[test]
fn minstrel_lets_a_held_ring_collapse_the_rate_and_climbs_back_after() {
    // the ESP32 library's Buffer Size of 6, which ath9k does not read (its window is 64)
    let mut l = aggregating_link(6, 3000);
    l.ap.as_mut().unwrap().cfg.profile = super::super::profile::OPENWRT_ATH9K;
    // Minstrel starts at MCS 0 and samples its way up: the hold comes once it is at the top
    let seen = rates_seen(&mut l, (300_000, 330_000), 1_300_000);
    let before = seen.iter().filter(|s| (200_000..300_000).contains(&s.0)).map(|s| s.1).max().unwrap();
    let during = seen.iter().filter(|s| (300_000..330_000).contains(&s.0)).map(|s| s.1).min().unwrap();
    let first_good = seen.iter().find(|s| s.0 >= 330_000 && s.2).map(|s| s.0).unwrap();
    let back = seen.iter().find(|s| s.0 >= 330_000 && s.1 == before).map(|s| s.0);
    let mut last = 0; for s in &seen { if s.1 != last { eprintln!("  {} µs: {} {}", s.0, s.1, s.2); last = s.1; } }
    eprintln!("ath9k, 30 ms hold: {before} before, down to {during} (100 kbit/s); first delivery {first_good} µs; back at {back:?} µs; {} given up", l.stats.given_up);
    assert_eq!(before, 650, "MCS 7 on a clean link");
    assert!(during < before, "a held ring brings the rate down");
    assert!(back.is_some_and(|b| b < 1_300_000), "and the rate recovers");
}

#[test]
fn mediatek_falls_per_mpdu_and_gives_the_frames_of_an_a_mpdu_up_one_at_a_time() {
    // the Keenetic and an ESP32 (short GI) whose ring is full for 300 ms: each MPDU goes 15 times
    // along the firmware's table, MCS 7 three times, MCS 0 three times, then alone at 6 and at
    // 1 Mbit/s, and is given up with a BlockAckReq past it before the next one goes on
    let mut l = aggregating_link(6, 400);
    {
        let ap = l.ap.as_mut().unwrap();
        ap.cfg.profile = super::super::profile::KEENETIC_KN1011;
        // (all 400 frames are queued at once: none may age out while the hold lasts)
        ap.cfg.profile.aqm = Aqm::Lifetime { us: 10_000_000 };
        ap.sta_caps.sgi20 = true;
    }
    let hold = 300_000;
    let mut seen = Vec::new();
    let mut t = 0;
    while t < 2_000_000 && (l.backlog().is_some() || l.on_air.is_some()) {
        let held = t < hold;
        let view = RxView { free_descriptors: if held { 0 } else { 64 }, free_bytes: 0, paced: false };
        if !nothing_due(&l, t) {
            if let Some(p) = l.rx_due(t, &view) {
                let accepted = if held { 0 } else { (1u64 << p.mpdus.len()) - 1 };
                let bar = (p.mpdus[0][0] == 0x84).then(|| u16::from_le_bytes([p.mpdus[0][18], p.mpdus[0][19]]) >> 4);
                let seqs: Vec<u16> = if bar.is_some() { Vec::new() } else { p.mpdus.iter().map(|f| u16::from_le_bytes([f[22], f[23]]) >> 4).collect() };
                seen.push((p.meta.timestamp_us, seqs, bar, super::super::phy::rate_100kbps(p.meta.phy)));
                l.rx_result(p.id, accepted, t);
            }
        }
        t = l.next_event_us().map_or(t + 1, |e| e.max(t + 1));
    }
    let of = |seq: u16| seen.iter().filter(|s| s.0 < hold && s.1.contains(&seq)).map(|s| (s.1.len(), s.3)).collect::<Vec<_>>();
    // the head: 3 A-MPDUs at MCS 7 (72.2), 3 at MCS 0 (7.2) with what fits 5.3 ms, then alone
    let head = of(0);
    assert_eq!(head.iter().map(|h| h.1).collect::<Vec<_>>(), [722, 722, 722, 72, 72, 72, 60, 60, 10, 10, 10, 10, 10, 10, 10], "{head:?}");
    assert!(head[..3].iter().all(|h| h.0 == 6) && head[3..6].iter().all(|h| h.0 == 3) && head[6..].iter().all(|h| h.0 == 1), "{head:?}");
    // the second frame was in the same A-MPDUs and goes on alone after the head is given up,
    // from its 7th transmission
    let second = of(1);
    assert_eq!(second.len(), 15);
    assert_eq!(second[6..].iter().map(|h| h.1).collect::<Vec<_>>(), [60, 60, 10, 10, 10, 10, 10, 10, 10]);
    // a BlockAckReq past each frame given up, one at a time
    let bars: Vec<u16> = seen.iter().filter_map(|s| s.2).collect();
    assert_eq!(bars.first(), Some(&1));
    let first_bar = seen.iter().position(|s| s.2 == Some(1)).unwrap();
    let second_alone = seen.iter().position(|s| s.1 == [1]).unwrap();
    assert!(first_bar < second_alone, "the head is given up before the next goes alone");
    let gave_up_at = seen[first_bar].0;
    eprintln!("the first frame given up {gave_up_at} µs into the hold; {} given up in it", l.stats.given_up);
    assert!((80_000..140_000).contains(&gave_up_at), "{gave_up_at}");
    // after the release the next frames start where the first was delivered (1 Mbit/s) and the
    // rate climbs one step per quick interval (100 ms): legacy for 200 ms, then MCS 0
    let after: Vec<&(u64, Vec<u16>, Option<u16>, u32)> = seen.iter().filter(|s| s.0 >= hold && !s.1.is_empty()).collect();
    assert_eq!(after[0].3, 10, "{:?}", &after[..3]);
    let first_ht = after.iter().find(|s| s.3 > 60).map(|s| s.0 - hold).unwrap();
    assert!((190_000..230_000).contains(&first_ht), "legacy for {first_ht} µs");
    assert!(l.txq.is_empty());
}

#[test]
fn a_full_queue_drops_new_packets_and_codel_drops_old_ones() {
    let mut l = aggregating_link(16, 0);
    l.ap.as_mut().unwrap().cfg.profile.queue_limit = 50;
    for i in 0..80 { let mut e = vec![2, 3, 4, 5, 6, 7, 2, 0x53, 0x49, 0x4d, 0, 2, 0x08, 0x00]; e.resize(1500, i as u8); l.eth_rx.push(e); }
    l.ingest(0);
    assert_eq!((l.txq.len(), l.stats.queue_drops), (50, 30));
    // packets that have waited beyond CoDel's target for an interval are dropped at the head
    let mut l = aggregating_link(16, 0);
    for i in 0..40 { let mut e = vec![2, 3, 4, 5, 6, 7, 2, 0x53, 0x49, 0x4d, 0, 2, 0x08, 0x00]; e.resize(1500, i as u8); l.eth_rx.push(e); }
    l.ingest(0);
    l.aqm(30_000);
    assert_eq!(l.stats.aqm_drops, 0, "above the target, but not yet for an interval");
    l.aqm(130_000);
    assert_eq!(l.stats.aqm_drops, 1, "one drop entering the dropping state");
    l.aqm(130_001);
    assert_eq!(l.stats.aqm_drops, 1, "the next one after interval / sqrt(count)");
    l.aqm(230_001);
    assert_eq!(l.stats.aqm_drops, 2);
    // a vendor lifetime drops everything older than it
    let mut l = aggregating_link(16, 10);
    l.ap.as_mut().unwrap().cfg.profile = super::super::profile::CONSUMER_BROADCOM;
    l.ingest(0);
    l.aqm(300_001);
    assert_eq!(l.stats.aqm_drops, 10);
}

#[test]
fn world_commands_place_move_and_wall_and_refuse_nonsense() {
    let mut l = aggregating_link(6, 0);
    assert!(l.medium.is_none(), "a fixed link until a command");
    l.command("device at 10,0", 0).unwrap();
    let at = l.ap().unwrap().at;
    let near = l.medium.as_ref().unwrap().rssi_dbm(&at, 0);
    l.command("move device to 60,0 speed 10", 1_000_000).unwrap();
    let far = l.medium.as_ref().unwrap().rssi_dbm(&at, 6_000_000);
    assert!(far < near - 20.0, "{near} dBm at 10 m, {far} at 60 m");
    l.command("wall 30,-5 30,5 concrete", 6_000_000).unwrap();
    assert!((l.medium.as_ref().unwrap().rssi_dbm(&at, 6_000_000) - (far - 15.0)).abs() < 1e-9);
    l.command("interference chan=6 power=-50 for 200ms", 7_000_000).unwrap();
    assert_eq!(l.busy_until(7_100_000), 7_200_000, "a strong interferer holds the medium");
    assert!(l.command("teleport device", 0).is_err());
    assert!(l.command("device at x,0", 0).is_err());
    l.command("medium off", 0).unwrap();
    assert!(l.medium.is_none());
}

#[test]
fn far_from_the_access_point_frames_are_lost_and_sent_again() {
    let mut l = aggregating_link(6, 30);
    l.command("device at 150,0", 0).unwrap();
    l.medium.as_mut().unwrap().shadowing_db = 0.0;
    let seen = run_station(&mut l, (0, 0), 64, 3_000_000);
    assert!(l.stats.retries > 0, "MCS 7 does not reach 150 m");
    assert!(seen.iter().any(|s| s.accepted != 0) || l.stats.given_up > 0);
    let at = l.ap().unwrap().at;
    assert!(l.medium.as_ref().unwrap().rssi_dbm(&at, 0) < -80.0);
}

#[test]
fn an_enterprise_access_point_reports_neighbours_and_asks_for_a_transition() {
    let mut cfg = config();
    cfg.profile = super::super::profile::ENTERPRISE;
    let mut l = Station::default();
    let mut ap = VirtualAp::new(cfg, false);
    ap.next_beacon_us = u64::MAX;
    ap.state = super::super::StaState::Associated;
    ap.sta = [2, 3, 4, 5, 6, 7];
    l.attach(Some(ap), None);
    l.command("ap AP2 chan=11 at 30,0", 0).unwrap();
    l.command("ap AP3 ssid=other chan=1", 0).unwrap();
    l.others.iter_mut().for_each(|a| a.next_beacon_us = u64::MAX);
    let mut beacon = Vec::new(); l.ap().unwrap().clone_ies_for_test(&mut beacon);
    assert!(beacon.windows(3).any(|w| w == [70, 5, 0x02]) && beacon.windows(5).any(|w| w == [127, 3, 0, 0, 0x08]), "RM capabilities and BSS transition in the beacon");
    // a neighbour report request from the station
    let mut req = vec![0xd0, 0, 0, 0];
    req.extend_from_slice(&config().bssid); req.extend_from_slice(&[2, 3, 4, 5, 6, 7]); req.extend_from_slice(&config().bssid);
    req.extend_from_slice(&[0, 0, 5, 4, 9]);
    l.station_tx(&req, TxVector::default(), 1_000);
    let resp = l.ap().unwrap().queue.iter().find(|f| f.frame.len() > 26 && f.frame[24] == 5 && f.frame[25] == 5).expect("a neighbour report").frame.clone();
    assert_eq!(resp[26], 9, "the request's dialog token");
    assert_eq!(&resp[27..29], &[52, 13], "one neighbour: AP2, the same SSID; not AP3");
    assert_eq!(&resp[29..35], &[0x02, 0x53, 0x49, 0x4d, 0x00, 0x02]);
    assert_eq!(&resp[39..42], &[81, 11, 7], "operating class 81, channel 11, HT");
    // a BSS transition request to AP2
    l.command("ap AP1 btm AP2", 2_000).unwrap();
    let btm = l.ap().unwrap().queue.iter().find(|f| f.frame.len() > 26 && f.frame[24] == 10 && f.frame[25] == 7).expect("a BTM request").frame.clone();
    assert_eq!(btm[27], 0x05, "a preferred candidate list, disassociation imminent");
    assert_eq!(&btm[31..33], &[52, 16], "the candidate with its preference subelement");
    assert!(l.command("ap AP3 btm AP2", 0).is_err(), "the station is not with AP3");
    // ten beacon intervals later (hostapd: 10 * 100 TU * 128/125 ms) the station is disassociated
    let ap = l.ap_mut().unwrap();
    ap.queue.clear();
    assert!(ap.step(1_025_000).iter().all(|f| f.frame[0] != 0xa0));
    let late = ap.step(1_026_000);
    let dis = late.iter().find(|f| f.frame[0] == 0xa0).expect("a disassociation");
    assert_eq!(&dis.frame[24..26], &[2, 0], "reason 2");
}
}

impl crate::ble::BleAir for Station {
    fn ble_heard(&mut self, channel: u8, from_us: u64, to_us: u64) -> Vec<crate::ble::Heard> {
        let heard = match &self.medium { Some(m) if !self.ble.peers.is_empty() => self.ble.heard(m, channel, from_us, to_us), _ => Vec::new() };
        if capture::on() { for h in &heard { self.ble.capture_adv(h); } }
        heard
    }
    fn ble_scan_request(&mut self, peer: usize, channel: u8, now_us: u64) -> Option<crate::ble::Heard> {
        let m = self.medium.as_mut()?;
        let h = self.ble.scan_request(m, peer, channel, now_us);
        if let (true, Some(h)) = (capture::on(), &h) { self.ble.capture_adv(h); }
        h
    }
    fn ble_device_tx(&mut self, channel: u8, pdu: &[u8], now_us: u64) { self.ble.device_tx(self.medium.as_mut(), channel, pdu, now_us) }
    fn ble_central_rssi(&mut self, now_us: u64) -> Option<f64> { self.ble.central_rssi(self.medium.as_ref()?, now_us) }
    fn ble_radio(&mut self, from_us: u64, to_us: u64, scan: bool) { self.ble.radio(from_us, to_us, scan) }
    fn ble_granted(&mut self, from_us: u64, to_us: u64) -> bool { self.ble.granted(from_us, to_us) }
    fn ble_adv_response(&mut self, channel: u8, pdu: &[u8], end_us: u64) -> Option<crate::ble::Heard> {
        let h = self.ble.adv_response(self.medium.as_mut()?, channel, pdu, end_us);
        if let (true, Some(h)) = (capture::on(), &h) { self.ble.capture_adv(h); }
        h
    }
    fn ble_conn_rx(&mut self, channel: u8, from_us: u64, to_us: u64) -> Option<crate::ble::Heard> {
        self.ble.conn_rx(self.medium.as_mut()?, channel, from_us, to_us)
    }
    fn ble_conn_tx(&mut self, channel: u8, pdu: &[u8], start_us: u64) {
        if let Some(m) = self.medium.as_mut() { self.ble.conn_tx(m, channel, pdu, start_us) }
    }
    fn ble_host_connect(&mut self) { self.ble.host_connect() }
    fn ble_host_send(&mut self, cid: u16, payload: &[u8]) { self.ble.host_send(cid, payload) }
    fn ble_host_poll(&mut self, now_us: u64) -> Option<crate::ble::link::HostEvent> { self.ble.host_poll(now_us) }
}

impl Station {
    /// The medium (made on first use) and the BR/EDR side, borrowed together.
    fn bt_parts(&mut self) -> (&crate::radio::Medium, &mut crate::bt::Bt) {
        self.medium_mut();
        (self.medium.as_ref().unwrap(), &mut self.bt)
    }
}

impl crate::bt::BtAir for Station {
    fn bt_inquiry_scan(&mut self, lap: u32, from_us: u64, to_us: u64) -> Option<u64> {
        let (m, bt) = self.bt_parts();
        bt.inquiry_scan(m, lap, from_us, to_us)
    }
    fn bt_inquiry_response(&mut self, fhs: &[u8], eir: Option<&[u8]>, at_us: u64) {
        let (m, bt) = self.bt_parts();
        bt.inquiry_response(m, fhs, eir, at_us)
    }
    fn bt_page_scan(&mut self, addr: &[u8; 6], from_us: u64, to_us: u64) -> Option<crate::bt::PageHit> {
        let (m, bt) = self.bt_parts();
        bt.page_scan(m, addr, from_us, to_us)
    }
    fn bt_acl_rx(&mut self, from_us: u64, to_us: u64) -> Option<(u64, crate::bt::Packet, i8)> {
        let (m, bt) = self.bt_parts();
        bt.acl_rx(m, from_us, to_us)
    }
    fn bt_acl_tx(&mut self, packet: &crate::bt::Packet, at_us: u64) {
        let (m, bt) = self.bt_parts();
        bt.acl_tx(m, packet, at_us)
    }
}
