//! Access point profiles (docs/world.md, "AP profiles"): the parameters of a named
//! implementation. Values without a source are marked **guess** here and in the README.
//!
//! Sources: hostapd.conf (beacon, DTIM, EDCA), ath9k's `init.c` (`max_rate_tries` 10), `ath9k.h`
//! and `xmit.c` (`ATH_MAX_SW_RETRIES` 30, 4 ms aggregates), mac80211's `tx.c` and `fq_impl.h`
//! (fq: 8192 packets, CoDel target 20 ms, interval 100 ms), mt76's `mt7915/init.c`
//! (`HAS_RATE_CONTROL`: the firmware chooses rates).

use crate::air::Phy;

/// How the access point chooses the rate of data to the station.
#[derive(Clone, Copy, Debug, PartialEq, emu_snap::Snap)]
pub enum RateControl {
    /// mac80211's Minstrel-HT, reimplemented from its documented behaviour (`rate.rs`)
    MinstrelHt,
    /// a vendor's firmware rate control, modelled as a PER-threshold stepper: down after
    /// `fail_ppdus` failed PPDUs in a row or a PER above `per_down`, one rate up after
    /// `up_after_us` at a PER below `per_up`. All four values are **guesses**.
    Stepper { fail_ppdus: u32, per_down: f64, per_up: f64, up_after_us: u64 },
    /// MediaTek's firmware rate adaptation (AGBS, `rate::Agbs`): judged every `interval_us`, and
    /// `quick_us` after a change; one rate down above `per_down` of failed transmissions, one up
    /// under `per_up` (both **guesses**); and the rate a frame was delivered at below the chosen
    /// one is where the next frames start
    Agbs { per_down: f64, per_up: f64, interval_us: u64, quick_us: u64 },
    /// the link's fixed rate (`--wifi ...,mcs=N` or `rate=`)
    Fixed,
}

/// How the access point's MAC sends a data MPDU again.
#[derive(Clone, Copy, Debug, PartialEq, Eq, emu_snap::Snap)]
pub enum TxRetry {
    /// ath9k's: an aggregate goes along the rate series the rate control chose when it was formed
    /// until a block-ack comes or the series is used up; then the driver sends each subframe
    /// whose retries are still under `subframe_tries` again in a later aggregate (checked before
    /// the series' tries are added) and gives the others up together. A single frame gets
    /// `max_rate_tries`. The Broadcom guesses keep this too: their firmware's rule is not known.
    Series,
    /// MediaTek's: every MPDU carries its own count of transmissions, `subframe_tries` for a frame
    /// that wants an ACK, single frames too (`MT_TXD3_REM_TX_COUNT` 15 in mt76,
    /// `MT_TX_LONG_RETRY` 0x0f in mt_wifi), counted alike in an A-MPDU and alone; each
    /// transmission goes at the entry of the firmware's rate table for that count
    /// (`rate::Agbs::entry`), an entry at a legacy rate as a single frame, so the frames of a
    /// failed A-MPDU go on one at a time and are given up one at a time, each with a BAR
    PerMpdu,
}

/// What bounds the access point's transmit window under a block-ack agreement, and how many
/// subframes an A-MPDU takes of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, emu_snap::Snap)]
pub enum BaWindow {
    /// the Buffer Size of the station's ADDBA response, as 802.11 bounds the originator, and an
    /// A-MPDU may fill it. mt76 hands that size to the MT7915's firmware (`ba_winsize =
    /// params->buf_size`, mt76_connac_mcu.c); for the other vendors' firmware it is a **guess**
    Recipient,
    /// ath9k: 8 << the station's A-MPDU length exponent (`IEEE80211_MIN_AMPDU_BUF <<
    /// ampdu_factor` on `IEEE80211_AMPDU_TX_OPERATIONAL`, main.c), whatever Buffer Size its ADDBA
    /// response gave, which mac80211 passes on (`params.buf_size`) and ath9k does not read; an
    /// A-MPDU takes at most half of the window (`h_baw` in `ath_tx_form_aggr`, xmit.c)
    AmpduExponent,
}

/// What limits the time a packet waits in the access point's queue.
#[derive(Clone, Copy, Debug, PartialEq, Eq, emu_snap::Snap)]
pub enum Aqm {
    /// CoDel (RFC 8289) as mac80211's fq_codel runs it per station queue
    Codel { target_us: u64, interval_us: u64 },
    /// packets older than this are dropped when they would be sent (**guess** for vendor firmware)
    Lifetime { us: u64 },
}

#[derive(Clone, Copy, Debug, PartialEq, emu_snap::Snap)]
pub struct Profile {
    pub name: &'static str,
    /// beacon interval in TU and DTIM period
    pub beacon_tu: u16,
    pub dtim: u8,
    /// EDCA best effort of the access point
    pub aifsn: u64,
    pub cw_min: u64,
    pub cw_max: u64,
    pub rate_control: RateControl,
    /// how data is sent again: a series per aggregate (ath9k) or per MPDU (MediaTek)
    pub tx_retry: TxRetry,
    /// rates in the multi-rate retry chain and the most tries of one (`TxRetry::Series`); the
    /// tries of a single frame there, and of a BlockAckReq everywhere
    pub mrr_rates: usize,
    pub max_rate_tries: u32,
    /// tries of a subframe under a block-ack agreement before it is given up (and a BAR sent);
    /// with `TxRetry::PerMpdu` the transmissions of every frame that wants an ACK
    pub subframe_tries: u32,
    /// the rate control hears of an aggregate only once one of its subframes completed
    /// (acknowledged or given up), as ath9k reports it; vendor firmware sees every one
    pub status_on_completion: bool,
    /// the longest A-MPDU in airtime
    pub ampdu_max_us: u64,
    /// what bounds the transmit window of a block-ack agreement
    pub ba_window: BaWindow,
    /// an RTS/CTS exchange before each try at a fallback entry of the rate series: Minstrel-HT
    /// flags every entry after the first `IEEE80211_TX_RC_USE_RTS_CTS` (`minstrel_ht_set_rate`)
    /// and ath9k sets the series' RTS flag from it (`ath_buf_set_rate`)
    pub rts_on_fallback: bool,
    /// an RTS/CTS exchange at this rate before every try of an A-MPDU: MediaTek's MAC protects
    /// every PPDU of 2 MPDUs or more (the packet-count threshold 2 of `PROTECT_CTRL` in mt76,
    /// `mt76_connac_mcu_set_rts_thresh`, and `DEFAULT_RTS_PKT_THLD` 2 in MediaTek's own driver);
    /// the rate is the firmware's
    pub rts_ampdu: Option<Phy>,
    /// packets the access point queues for one station and TID; more are dropped
    pub queue_limit: usize,
    pub aqm: Aqm,
    /// 802.11k neighbour reports and 802.11v BSS transition management (hostapd.conf
    /// `rrm_neighbor_report`, `bss_transition`), as enterprise access points run them
    pub roaming: bool,
    /// 802.11r fast BSS transition with FT-PSK (hostapd.conf `wpa_key_mgmt=WPA-PSK FT-PSK`,
    /// `ft_over_ds=0`, `ft_psk_generate_local=1`): every access point of the SSID derives the keys
    /// from the passphrase itself
    pub fast_transition: bool,
    /// 802.11ax: HE Capabilities and HE Operation in beacons and responses, HE SU data to a
    /// station that offers HE (hostapd.conf `ieee80211ax=1` on a radio that has it)
    pub he: bool,
}

/// OFDM 12 Mbit/s, the Keenetic's RTS rate in MicroStation's capture.
const RTS_12: Phy = Phy::Ofdm { mbps: 12 };

const MAC80211_CODEL: Aqm = Aqm::Codel { target_us: 20_000, interval_us: 100_000 };

/// OpenWrt with an ath9k radio: everything in mac80211 and the driver's software.
pub const OPENWRT_ATH9K: Profile = Profile {
    name: "openwrt-ath9k", beacon_tu: 100, dtim: 2, aifsn: 3, cw_min: 15, cw_max: 63,
    rate_control: RateControl::MinstrelHt, tx_retry: TxRetry::Series, mrr_rates: 4, max_rate_tries: 10, subframe_tries: 30, status_on_completion: true,
    ampdu_max_us: 4000, ba_window: BaWindow::AmpduExponent, rts_on_fallback: true, rts_ampdu: None,
    // fq's 8192 packets are shared by all stations; with one station they are its own
    queue_limit: 8192, aqm: MAC80211_CODEL, roaming: false, fast_transition: false, he: false,
};

/// MediaTek's firmware rate adaptation as mt76 configures it for the MT7915 (`mt7915_mcu_bss_ra_tlv`:
/// `algo` 4, AGBS; `interval` 500 ms, `fast_interval` 100 ms) and MediaTek's own driver
/// (`DEF_RA_TIME_INTRVAL` 500, `DEF_QUICK_RA_TIME_INTERVAL` 100); its thresholds are **guesses**.
const MTK_AGBS: RateControl = RateControl::Agbs { per_down: 0.30, per_up: 0.10, interval_us: 500_000, quick_us: 100_000 };

/// OpenWrt with an mt7915: mac80211's queues, the firmware's rate control and MediaTek's MAC.
pub const OPENWRT_MT7915: Profile = Profile {
    name: "openwrt-mt7915",
    rate_control: MTK_AGBS,
    // every frame that wants an ACK goes at most 15 times (`MT_TXD3_REM_TX_COUNT` 15 in
    // `mt76_connac2_mac_write_txwi`), along the firmware's rate table per MPDU
    tx_retry: TxRetry::PerMpdu,
    subframe_tries: 15,
    status_on_completion: false,
    ampdu_max_us: 5300,         // guess: aPPDUMaxTime
    ba_window: BaWindow::Recipient,
    rts_on_fallback: false,
    // the MAC protects every A-MPDU (mt76 sets the packet-count threshold to 2); the rate is the
    // firmware's: the Keenetic's 12 Mbit/s, **guess**
    rts_ampdu: Some(RTS_12),
    // the MT7915 is an 802.11ax radio (mt76 `mt7915_init_he_caps`); OpenWrt turns HE on with an
    // HE htmode
    he: true,
    ..OPENWRT_ATH9K
};

/// A consumer router with a Broadcom radio: rate control and queues in firmware. Guesses all.
pub const CONSUMER_BROADCOM: Profile = Profile {
    name: "consumer-broadcom", beacon_tu: 100, dtim: 1, aifsn: 3, cw_min: 15, cw_max: 63,
    rate_control: RateControl::Stepper { fail_ppdus: 2, per_down: 0.30, per_up: 0.10, up_after_us: 100_000 },
    tx_retry: TxRetry::Series, mrr_rates: 4, max_rate_tries: 7, subframe_tries: 10, status_on_completion: false, ampdu_max_us: 4000,
    ba_window: BaWindow::Recipient, rts_on_fallback: false, rts_ampdu: None, queue_limit: 1024, aqm: Aqm::Lifetime { us: 300_000 }, roaming: false, fast_transition: false, he: false,
};

/// An enterprise access point: like the consumer one (guesses), with 802.11k/v/r.
pub const ENTERPRISE: Profile = Profile { name: "enterprise", roaming: true, fast_transition: true, ..CONSUMER_BROADCOM };

/// The Keenetic Giga (Hero) KN-1011, the router MicroStation's measurements were made on: an
/// MT7621A with one MT7915DAN (plus MT7975DN) serving 2.4 and 5 GHz (Keenetic's specification
/// sheet; iXBT's review, ixbt.com/live/comments/1673291; TechInfoDepot's Keenetic list), driven
/// by MediaTek's own driver in KeeneticOS ("Wi-Fi wireless driver ... version 7.5.0.0" in the
/// KeeneticOS 3.7 release notes), not mt76. What is public about the chip comes from mt76, which
/// drives the same firmware and MAC:
/// - the firmware chooses rates (`HAS_RATE_CONTROL`, `STA_REC_RA` with `auto_rate`) with
///   MediaTek's AGBS rate adaptation (`algo` 4 in mt76, `RATE_ALG_AGBS` in mt_wifi), judged every
///   500 ms and 100 ms after a change; its thresholds are **guesses** (`rate::Agbs`);
/// - a frame that wants an ACK is sent at most 15 times (`MT_TXD3_REM_TX_COUNT` 15,
///   mt76_connac_mac.c; `MT_TX_LONG_RETRY` 0x0f in MediaTek's own driver, mt_wifi 7.3.0.1
///   `mac/mt_fmac.c` and `mt_fmac.h`), counted per MPDU across A-MPDU and single tries;
/// - every A-MPDU goes behind an RTS/CTS (`DEFAULT_RTS_PKT_THLD` 2 in mt_wifi, the packet-count
///   threshold 2 in mt76, an RTS before each transmission in MicroStation's capture);
/// - the hardware falls back per MPDU along a rate table the firmware writes from its chosen
///   rate (`MtAsicMcsLutUpdateCoreAGBS` in mt_wifi: the chosen rate and a row of a fallback
///   table whose values are not public); the entries are the capture's: MCS 0, then single
///   frames at OFDM 6 and CCK 1 Mbit/s (`rate::Agbs`; the chosen rate's own tries a **guess**);
/// - the hardware sends the BAR itself (`MT_AGG_MRCR_BAR_CNT_LIMIT`), modelled as the others';
/// - the firmware's block-ack window is the station's Buffer Size (mt76's `ba_winsize`).
///
/// The vendor driver's queue per station and any packet lifetime are not public: the consumer
/// profile's 1024 packets and 300 ms are **guesses**, as are DTIM 1 and the longest A-MPDU.
pub const KEENETIC_KN1011: Profile = Profile {
    name: "keenetic-kn1011", beacon_tu: 100, dtim: 1, aifsn: 3, cw_min: 15, cw_max: 63,
    rate_control: MTK_AGBS, tx_retry: TxRetry::PerMpdu,
    // `max_rate_tries` is the BlockAckReq's here (`MT_AGG_MRCR_BAR_CNT_LIMIT`, its value not
    // public: **guess**); `mrr_rates` is not used by MediaTek's MAC
    mrr_rates: 4, max_rate_tries: 4, subframe_tries: 15, status_on_completion: false, ampdu_max_us: 5300,
    ba_window: BaWindow::Recipient, rts_on_fallback: false,
    // RTS/CTS before every A-MPDU try, as MediaTek's own driver configures the MAC
    // (`DEFAULT_RTS_PKT_THLD` 2) and MicroStation's capture shows (an RTS before each of the
    // access point's transmissions to the station); at 12 Mbit/s, the rate of 81-83 % of the RTS
    // frames captured (the others 6 and 24 Mbit/s; the firmware's rule is not known)
    rts_ampdu: Some(RTS_12),
    queue_limit: 1024, aqm: Aqm::Lifetime { us: 300_000 }, roaming: false, fast_transition: false,
    // an MT7915 and sold as Wi-Fi 6 (AX1800), but whether KeeneticOS turns HE on in 2.4 GHz is
    // not known: off, as the measurements were made with an HT station anyway
    he: false,
};

/// The access point MicroStation measured on: the Keenetic KN-1011.
pub const BENCH: Profile = Profile { name: "bench", ..KEENETIC_KN1011 };

pub const PROFILES: [Profile; 6] = [OPENWRT_ATH9K, OPENWRT_MT7915, CONSUMER_BROADCOM, ENTERPRISE, KEENETIC_KN1011, BENCH];

impl Profile {
    pub fn by_name(name: &str) -> Option<Profile> { PROFILES.into_iter().find(|p| p.name == name) }
    /// The transmissions of a single frame that wants an ACK (management, data outside the queue).
    pub fn single_tries(&self) -> u32 { match self.tx_retry { TxRetry::PerMpdu => self.subframe_tries, TxRetry::Series => self.max_rate_tries } }
}

impl Default for Profile { fn default() -> Self { OPENWRT_ATH9K } }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profiles_are_found_by_name_and_keep_their_sources_values() {
        let p = Profile::by_name("openwrt-ath9k").unwrap();
        assert_eq!((p.max_rate_tries, p.subframe_tries, p.ampdu_max_us, p.queue_limit), (10, 30, 4000, 8192));
        assert_eq!(p.aqm, Aqm::Codel { target_us: 20_000, interval_us: 100_000 });
        let k = Profile::by_name("keenetic-kn1011").unwrap();
        assert_eq!((k.tx_retry, k.subframe_tries, k.single_tries()), (TxRetry::PerMpdu, 15, 15), "REM_TX_COUNT, MT_TX_LONG_RETRY");
        assert_eq!(k.rate_control, RateControl::Agbs { per_down: 0.30, per_up: 0.10, interval_us: 500_000, quick_us: 100_000 });
        assert_eq!((p.tx_retry, p.single_tries()), (TxRetry::Series, 10));
        assert_eq!(Profile::by_name("bench").unwrap().rate_control, k.rate_control, "the bench is the Keenetic");
        assert_eq!(k.rts_ampdu, Some(Phy::Ofdm { mbps: 12 }), "MediaTek protects A-MPDUs; the capture's RTS rate");
        assert_eq!(p.rts_ampdu, None);
        let m = Profile::by_name("openwrt-mt7915").unwrap();
        assert_eq!((m.rate_control, m.tx_retry), (k.rate_control, TxRetry::PerMpdu), "the same firmware and MAC");
        assert!(matches!(Profile::by_name("consumer-broadcom").unwrap().rate_control, RateControl::Stepper { .. }));
        assert!(Profile::by_name("linksys").is_none());
    }
}
