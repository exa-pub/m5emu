//! Rate control of the access point's data to the station.
//!
//! **Minstrel-HT** is reimplemented from its documented behaviour (docs/world.md, "Rate
//! control"; Linux `net/mac80211/rc80211_minstrel_ht.c` is GPL-2.0-only and is not copied):
//!
//! - per rate, attempts and successes in the current interval; every 50 ms
//!   (`update_interval`) the success ratio enters an EWMA that keeps 75 % of the old value
//!   (`EWMA_LEVEL` 96/128);
//! - a rate's throughput is its probability (capped at 90 %, and zero below 10 %) times what it
//!   moves per unit of airtime;
//! - the multi-rate retry chain is the two best throughputs and the best probability; each stage
//!   gets as many tries as fit in 6 ms (`segment_size`), at most `max_rate_tries`, and 2 when its
//!   probability is under 20 %;
//! - every 20 ms (`MINSTREL_SAMPLE_INTERVAL`) one transmission samples another rate;
//! - a missing block-ack counts every subframe as an attempt without success;
//! - **fast downgrade**: once the best-throughput rate has more than 30 attempts in the interval
//!   at under 25 % success, it moves down without waiting for the update (the rule as
//!   docs/world.md states it);
//! - in 2.4 GHz the CCK rates take part, so the rate can fall to 1 Mbit/s.
//!
//! The **vendor stepper** stands for rate control in firmware (Broadcom, mt7915), whose rules are
//! not published: see [`super::profile::RateControl::Stepper`].

use crate::air::Phy;
use crate::clock::SplitMix64;
use super::phy::airtime_us;

const UPDATE_US: u64 = 50_000;
const SAMPLE_US: u64 = 20_000;
const SEGMENT_US: u64 = 6_000;
/// The EWMA keeps 96/128 of the old probability.
const EWMA_OLD: f64 = 0.75;

/// The rates an access point may use with a station, slowest first: CCK, then HT MCS 0-7 (one
/// stream, 20 MHz, long guard interval) for an HT station, else the OFDM rates.
pub fn rate_set(ht: bool) -> Vec<Phy> {
    let mut v: Vec<Phy> = [10u16, 20, 55, 110].iter().map(|&r| Phy::Dsss { rate_100kbps: r, short_preamble: false }).collect();
    if ht { v.extend((0..8).map(|mcs| Phy::Ht { mcs, sgi: false, bw40: false })); }
    else { v.extend([6u8, 9, 12, 18, 24, 36, 48, 54].iter().map(|&mbps| Phy::Ofdm { mbps })); }
    // CCK 11 Mbit/s is faster than HT MCS 0 (6.5) and OFDM 6 and 9: order by what a full frame
    // moves per µs, as Minstrel compares them
    v.sort_by_key(|&p| airtime_us(p, 1538));
    v.reverse();
    v
}

/// One stage of the multi-rate retry chain: an index into the rate set and its tries.
#[derive(Clone, Copy, Debug, PartialEq, Eq, emu_snap::Snap)]
pub struct Stage { pub rate: usize, pub tries: u32 }

#[derive(Clone, Copy, Debug, Default, emu_snap::Snap)]
struct Stats { attempts: u32, success: u32, prob: Option<f64> }

#[derive(emu_snap::Snap)]
pub struct Minstrel {
    pub rates: Vec<Phy>,
    stats: Vec<Stats>,
    pub max_tp: [usize; 2],
    pub max_prob: usize,
    max_rate_tries: u32,
    mrr_rates: usize,
    last_update_us: u64,
    last_sample_us: u64,
    rng: SplitMix64,
    /// the average number of MPDUs per PPDU (EWMA), for the throughput of a rate
    avg_ampdu: f64,
    /// the last chain leads with a sampled rate: its PPDU is a rate control probe, sent alone
    pub sampling: bool,
}

impl Minstrel {
    /// Before any statistics, the fastest rates are tried first and the slowest is the fallback.
    pub fn new(rates: Vec<Phy>, max_rate_tries: u32, mrr_rates: usize, rng: SplitMix64, now_us: u64) -> Self {
        let n = rates.len();
        Minstrel { stats: vec![Stats::default(); n], max_tp: [n - 1, n.saturating_sub(2)], max_prob: 0, max_rate_tries, mrr_rates,
                   last_update_us: now_us, last_sample_us: now_us, rng, avg_ampdu: 1.0, sampling: false, rates }
    }
    fn prob(&self, i: usize) -> f64 { self.stats[i].prob.unwrap_or(0.0) }
    /// Bytes per µs a rate moves at its probability, A-MPDUs of the average length.
    fn throughput(&self, i: usize) -> f64 {
        let p = self.prob(i);
        if p < 0.10 { return 0.0; }
        let n = if matches!(self.rates[i], Phy::Ht { .. }) { self.avg_ampdu.max(1.0) } else { 1.0 };
        let bytes = 1538.0 * n;
        p.min(0.90) * bytes / airtime_us(self.rates[i], bytes as usize) as f64
    }
    /// Tries of an average PPDU that fit in the 6 ms segment, at most `max_rate_tries`, 2 below
    /// 20 % (`minstrel_calc_retransmit`, `minstrel_ht_set_rate`).
    fn tries(&self, i: usize) -> u32 {
        let n = if matches!(self.rates[i], Phy::Ht { .. }) { self.avg_ampdu.max(1.0) } else { 1.0 };
        let fit = (SEGMENT_US / airtime_us(self.rates[i], (1538.0 * n) as usize).max(1)) as u32;
        let t = fit.clamp(1, self.max_rate_tries);
        if self.stats[i].prob.is_some() && self.prob(i) < 0.20 { t.min(2) } else { t }
    }
    /// The retry chain for the next PPDU at `now_us`: a sampled rate first every 20 ms.
    pub fn chain(&mut self, now_us: u64) -> Vec<Stage> {
        self.update(now_us);
        let mut chain = Vec::with_capacity(self.mrr_rates);
        self.sampling = false;
        if now_us.saturating_sub(self.last_sample_us) >= SAMPLE_US {
            self.last_sample_us = now_us;
            // a rate faster than the best one: what might do better
            let candidates: Vec<usize> = (self.max_tp[0] + 1..self.rates.len()).collect();
            if !candidates.is_empty() {
                let i = candidates[self.rng.below(candidates.len() as u64) as usize];
                chain.push(Stage { rate: i, tries: 1 });
                self.sampling = true;
            }
        }
        for i in [self.max_tp[0], self.max_tp[1], self.max_prob] {
            if chain.len() < self.mrr_rates && chain.last().is_none_or(|s: &Stage| s.rate != i) { chain.push(Stage { rate: i, tries: self.tries(i) }); }
        }
        chain
    }
    /// What one series entry did for a PPDU of `ampdu_len` MPDUs: `attempts` (its tries ×
    /// `ampdu_len`) and the subframes acknowledged at it (the last entry tried; 0 otherwise),
    /// as `minstrel_ht_tx_status` counts them.
    pub fn feedback(&mut self, i: usize, attempts: u32, acked: u32, ampdu_len: u32, now_us: u64) {
        let s = &mut self.stats[i];
        s.attempts += attempts;
        s.success += acked;
        if ampdu_len > 1 { self.avg_ampdu = self.avg_ampdu * EWMA_OLD + ampdu_len as f64 * (1.0 - EWMA_OLD); }
        // fast downgrade of the best-throughput rate
        let s = self.stats[i];
        if i == self.max_tp[0] && s.attempts > 30 && s.success * 4 < s.attempts {
            self.downgrade();
        }
        self.update(now_us);
    }
    /// Move the best-throughput rates one step down.
    fn downgrade(&mut self) {
        if self.max_tp[0] == 0 { return; }
        let lower = self.max_tp[0] - 1;
        let below = |i: usize| i.min(lower);
        self.max_tp = [lower, below(self.max_tp[1]).min(lower.saturating_sub(1))];
        self.max_prob = self.max_prob.min(self.max_tp[1]);
        // the statistics of the rate that failed start again
        let s = &mut self.stats[lower + 1];
        let cur = if s.attempts > 0 { s.success as f64 / s.attempts as f64 } else { 0.0 };
        s.prob = Some(s.prob.map_or(cur, |p| p * EWMA_OLD + cur * (1.0 - EWMA_OLD)));
        s.attempts = 0; s.success = 0;
    }
    /// The 50 ms update: probabilities from the interval's counts, then the chain's rates.
    fn update(&mut self, now_us: u64) {
        if now_us.saturating_sub(self.last_update_us) < UPDATE_US { return; }
        self.last_update_us = now_us;
        for s in &mut self.stats {
            if s.attempts == 0 { continue; }
            let cur = s.success as f64 / s.attempts as f64;
            s.prob = Some(s.prob.map_or(cur, |p| p * EWMA_OLD + cur * (1.0 - EWMA_OLD)));
            s.attempts = 0; s.success = 0;
        }
        let tested: Vec<usize> = (0..self.rates.len()).filter(|&i| self.stats[i].prob.is_some()).collect();
        if tested.is_empty() { return; }
        let mut by_tp = tested.clone();
        by_tp.sort_by(|&a, &b| self.throughput(b).total_cmp(&self.throughput(a)).then(b.cmp(&a)));
        // with nothing that moves data, the chain stays as it is
        if self.throughput(by_tp[0]) > 0.0 {
            self.max_tp[0] = by_tp[0];
            self.max_tp[1] = *by_tp.get(1).unwrap_or(&by_tp[0]);
        }
        // the best probability, the faster of two above 95 %
        self.max_prob = *tested.iter().max_by(|&&a, &&b| {
            let (pa, pb) = (self.prob(a).min(0.95), self.prob(b).min(0.95));
            pa.total_cmp(&pb).then(a.cmp(&b))
        }).unwrap();
    }
    pub fn probability(&self, i: usize) -> Option<f64> { self.stats[i].prob }
}

/// The vendor model: one current rate, stepped by its packet error rate.
#[derive(emu_snap::Snap)]
pub struct Stepper {
    pub rates: Vec<Phy>,
    pub current: usize,
    fail_ppdus: u32, per_down: f64, per_up: f64, up_after_us: u64, max_rate_tries: u32,
    /// failed PPDUs in a row, MPDUs sent and lost since the rate last changed, and when
    failed_run: u32, sent: u32, lost: u32, since_us: u64,
}

impl Stepper {
    pub fn new(rates: Vec<Phy>, fail_ppdus: u32, per_down: f64, per_up: f64, up_after_us: u64, max_rate_tries: u32, now_us: u64) -> Self {
        let current = rates.len() - 1;
        Stepper { rates, current, fail_ppdus, per_down, per_up, up_after_us, max_rate_tries, failed_run: 0, sent: 0, lost: 0, since_us: now_us }
    }
    pub fn chain(&mut self) -> Vec<Stage> {
        // the current rate and the two below it (**guess**)
        (0..3).filter_map(|k| self.current.checked_sub(k)).map(|rate| Stage { rate, tries: self.max_rate_tries }).collect()
    }
    fn set(&mut self, i: usize, now_us: u64) { self.current = i; self.failed_run = 0; self.sent = 0; self.lost = 0; self.since_us = now_us; }
    pub fn feedback(&mut self, i: usize, attempts: u32, acked: u32, ampdu_len: u32, now_us: u64) {
        if i != self.current { return; }
        let mpdus = if acked > 0 { ampdu_len } else { attempts };
        self.sent += mpdus; self.lost += mpdus - acked;
        self.failed_run = if acked == 0 { self.failed_run + 1 } else { 0 };
        let per = self.lost as f64 / self.sent.max(1) as f64;
        if self.current > 0 && (self.failed_run >= self.fail_ppdus || (self.sent >= 10 && per > self.per_down)) {
            self.set(self.current - 1, now_us);
        } else if self.current + 1 < self.rates.len() && now_us.saturating_sub(self.since_us) >= self.up_after_us && per < self.per_up {
            self.set(self.current + 1, now_us);
        }
    }
}

/// The access point's rate control for one station.
#[derive(emu_snap::Snap)]
pub enum RateCtl { Minstrel(Minstrel), Stepper(Stepper), Fixed(Vec<Phy>) }

impl RateCtl {
    pub fn rates(&self) -> &[Phy] {
        match self { RateCtl::Minstrel(m) => &m.rates, RateCtl::Stepper(s) => &s.rates, RateCtl::Fixed(r) => r }
    }
    pub fn chain(&mut self, now_us: u64, max_rate_tries: u32) -> Vec<Stage> {
        match self { RateCtl::Minstrel(m) => m.chain(now_us), RateCtl::Stepper(s) => s.chain(), RateCtl::Fixed(_) => vec![Stage { rate: 0, tries: max_rate_tries }] }
    }
    pub fn feedback(&mut self, i: usize, attempts: u32, acked: u32, ampdu_len: u32, now_us: u64) {
        match self { RateCtl::Minstrel(m) => m.feedback(i, attempts, acked, ampdu_len, now_us), RateCtl::Stepper(s) => s.feedback(i, attempts, acked, ampdu_len, now_us), RateCtl::Fixed(_) => {} }
    }
    /// The rate data goes at now (the chain's first stage), for the report.
    pub fn current(&self) -> Phy {
        match self { RateCtl::Minstrel(m) => m.rates[m.max_tp[0]], RateCtl::Stepper(s) => s.rates[s.current], RateCtl::Fixed(r) => r[0] }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn minstrel() -> Minstrel { Minstrel::new(rate_set(true), 10, 4, SplitMix64::new(1), 0) }
    fn mcs(m: &Minstrel, i: usize) -> Phy { m.rates[i] }

    #[test]
    fn the_rate_set_has_cck_and_ht_slowest_first() {
        let r = rate_set(true);
        assert_eq!(r.len(), 12);
        assert_eq!(r[0], Phy::Dsss { rate_100kbps: 10, short_preamble: false });
        assert_eq!(r[11], Phy::Ht { mcs: 7, sgi: false, bw40: false });
        assert!(r.windows(2).all(|w| airtime_us(w[0], 1538) >= airtime_us(w[1], 1538)));
    }

    #[test]
    fn it_starts_fast_and_keeps_a_rate_that_works() {
        let mut m = minstrel();
        let top = m.rates.len() - 1;
        for t in 0..20 {
            let c = m.chain(t * 5_000);
            let first = c.iter().find(|s| s.rate == top).copied().expect("the fastest rate in the chain");
            assert!(first.tries >= 1 && first.tries <= 10);
            m.feedback(top, 6, 6, 6, t * 5_000);
        }
        assert_eq!(m.max_tp[0], top);
        assert!(m.probability(top).unwrap() > 0.99);
    }

    #[test]
    fn the_ewma_keeps_three_quarters_of_the_old_probability_every_50_ms() {
        let mut m = minstrel();
        let top = m.rates.len() - 1;
        m.feedback(top, 10, 10, 10, 1_000);
        m.feedback(top, 1, 1, 1, 50_000);                       // the update: 11/11
        assert_eq!(m.probability(top), Some(1.0));
        m.feedback(top, 10, 5, 10, 60_000);
        m.feedback(top, 10, 5, 10, 99_999);                      // within the interval: no change yet
        assert_eq!(m.probability(top), Some(1.0));
        m.feedback(top, 0, 0, 0, 100_000);                      // 10/20 enters at 25 %
        assert!((m.probability(top).unwrap() - (0.75 + 0.25 * 0.5)).abs() < 1e-9);
    }

    #[test]
    fn missing_block_acks_downgrade_fast_after_30_attempts_under_25_percent() {
        let mut m = minstrel();
        let top = m.rates.len() - 1;
        // five unanswered A-MPDUs of 6 = 30 attempts: not yet
        for k in 0..5 { m.feedback(top, 6, 0, 6, 1_000 + k); }
        assert_eq!(m.max_tp[0], top, "30 attempts are not more than 30");
        m.feedback(top, 6, 0, 6, 1_010);
        assert!(m.max_tp[0] < top, "down without waiting for the 50 ms update");
        assert_eq!(mcs(&m, m.max_tp[0]), Phy::Ht { mcs: 6, sgi: false, bw40: false });
        // and again, one A-MPDU set at a time, as long as nothing is answered: down to CCK
        let mut t = 2_000;
        while m.max_tp[0] > 0 { let r = m.max_tp[0]; for _ in 0..6 { m.feedback(r, 6, 0, 6, t); t += 1; } }
        assert_eq!(mcs(&m, 0), Phy::Dsss { rate_100kbps: 10, short_preamble: false }, "1 Mbit/s at the bottom");
        assert!(t < 50_000, "all within one update interval");
    }

    #[test]
    fn a_rate_under_20_percent_gets_two_tries() {
        let mut m = minstrel();
        let i = 5;
        m.feedback(i, 10, 1, 10, 1_000);
        m.chain(60_000);
        assert!(m.tries(i) <= 2);
        assert!(m.tries(m.rates.len() - 1) <= 10);
    }

    #[test]
    fn a_sample_rate_leads_the_chain_every_20_ms() {
        let mut m = minstrel();
        m.max_tp = [5, 4];
        let a = m.chain(1_000);
        let b = m.chain(25_000);
        assert!(a.len() <= 4 && b.len() <= 4);
        assert_eq!(b[0].tries, 1, "the sample is tried once");
    }

    #[test]
    fn the_stepper_steps_down_on_failures_and_probes_up_later() {
        let mut s = Stepper::new(rate_set(true), 2, 0.30, 0.10, 100_000, 7, 0);
        let top = s.current;
        s.feedback(top, 4, 0, 4, 1_000);
        assert_eq!(s.current, top);
        s.feedback(top, 4, 0, 4, 2_000);
        assert_eq!(s.current, top - 1, "two failed PPDUs in a row");
        s.feedback(top - 1, 4, 4, 4, 50_000);
        assert_eq!(s.current, top - 1);
        s.feedback(top - 1, 4, 4, 4, 102_000);
        assert_eq!(s.current, top, "100 ms clean: one up");
    }
}
