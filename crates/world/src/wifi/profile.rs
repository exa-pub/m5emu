//! Access point profiles (docs/world.md, "AP profiles"): the parameters of a named
//! implementation. Values without a source are marked **guess** here and in the README.
//!
//! Sources: hostapd.conf (beacon, DTIM, EDCA), ath9k's `init.c` (`max_rate_tries` 10), `ath9k.h`
//! and `xmit.c` (`ATH_MAX_SW_RETRIES` 30, 4 ms aggregates), mac80211's `tx.c` and `fq_impl.h`
//! (fq: 8192 packets, CoDel target 20 ms, interval 100 ms), mt76's `mt7915/init.c`
//! (`HAS_RATE_CONTROL`: the firmware chooses rates).

/// How the access point chooses the rate of data to the station.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RateControl {
    /// mac80211's Minstrel-HT, reimplemented from its documented behaviour (`rate.rs`)
    MinstrelHt,
    /// a vendor's firmware rate control, modelled as a PER-threshold stepper: down after
    /// `fail_ppdus` failed PPDUs in a row or a PER above `per_down`, one rate up after
    /// `up_after_us` at a PER below `per_up`. All four values are **guesses**.
    Stepper { fail_ppdus: u32, per_down: f64, per_up: f64, up_after_us: u64 },
    /// the link's fixed rate (`--wifi ...,mcs=N` or `rate=`)
    Fixed,
}

/// What limits the time a packet waits in the access point's queue.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Aqm {
    /// CoDel (RFC 8289) as mac80211's fq_codel runs it per station queue
    Codel { target_us: u64, interval_us: u64 },
    /// packets older than this are dropped when they would be sent (**guess** for vendor firmware)
    Lifetime { us: u64 },
}

#[derive(Clone, Copy, Debug, PartialEq)]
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
    /// rates in the multi-rate retry chain and the most tries of one
    pub mrr_rates: usize,
    pub max_rate_tries: u32,
    /// tries of a subframe under a block-ack agreement before it is given up (and a BAR sent)
    pub subframe_tries: u32,
    /// the longest A-MPDU in airtime
    pub ampdu_max_us: u64,
    /// packets the access point queues for one station and TID; more are dropped
    pub queue_limit: usize,
    pub aqm: Aqm,
    /// 802.11k neighbour reports and 802.11v BSS transition management (hostapd.conf
    /// `rrm_neighbor_report`, `bss_transition`), as enterprise access points run them
    pub roaming: bool,
}

const MAC80211_CODEL: Aqm = Aqm::Codel { target_us: 20_000, interval_us: 100_000 };

/// OpenWrt with an ath9k radio: everything in mac80211 and the driver's software.
pub const OPENWRT_ATH9K: Profile = Profile {
    name: "openwrt-ath9k", beacon_tu: 100, dtim: 2, aifsn: 3, cw_min: 15, cw_max: 63,
    rate_control: RateControl::MinstrelHt, mrr_rates: 4, max_rate_tries: 10, subframe_tries: 30,
    ampdu_max_us: 4000,
    // fq's 8192 packets are shared by all stations; with one station they are its own
    queue_limit: 8192, aqm: MAC80211_CODEL, roaming: false,
};

/// OpenWrt with an mt7915: mac80211's queues, the firmware's rate control.
pub const OPENWRT_MT7915: Profile = Profile {
    name: "openwrt-mt7915",
    rate_control: RateControl::Stepper { fail_ppdus: 2, per_down: 0.30, per_up: 0.10, up_after_us: 100_000 },
    subframe_tries: 15,         // guess
    ampdu_max_us: 5300,         // guess: aPPDUMaxTime
    ..OPENWRT_ATH9K
};

/// A consumer router with a Broadcom radio: rate control and queues in firmware. Guesses all.
pub const CONSUMER_BROADCOM: Profile = Profile {
    name: "consumer-broadcom", beacon_tu: 100, dtim: 1, aifsn: 3, cw_min: 15, cw_max: 63,
    rate_control: RateControl::Stepper { fail_ppdus: 2, per_down: 0.30, per_up: 0.10, up_after_us: 100_000 },
    mrr_rates: 4, max_rate_tries: 7, subframe_tries: 10, ampdu_max_us: 4000,
    queue_limit: 1024, aqm: Aqm::Lifetime { us: 300_000 }, roaming: false,
};

/// An enterprise access point: like the consumer one (guesses), with 802.11k/v.
pub const ENTERPRISE: Profile = Profile { name: "enterprise", roaming: true, ..CONSUMER_BROADCOM };

/// The access point MicroStation measured on, whose model is unknown: taken to be ath9k.
pub const BENCH: Profile = Profile { name: "bench", ..OPENWRT_ATH9K };

pub const PROFILES: [Profile; 5] = [OPENWRT_ATH9K, OPENWRT_MT7915, CONSUMER_BROADCOM, ENTERPRISE, BENCH];

impl Profile {
    pub fn by_name(name: &str) -> Option<Profile> { PROFILES.into_iter().find(|p| p.name == name) }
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
        assert_eq!(Profile::by_name("bench").unwrap().rate_control, RateControl::MinstrelHt);
        assert!(matches!(Profile::by_name("openwrt-mt7915").unwrap().rate_control, RateControl::Stepper { .. }));
        assert!(Profile::by_name("linksys").is_none());
    }
}
