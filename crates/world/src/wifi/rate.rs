//! Rate control of the access point's data to the station.
//!
//! **Minstrel-HT** as Linux v6.12 runs it (it has no HE groups: mac80211 drives HE radios whose
//! firmware chooses the rates, and an HE station of an ath9k access point is an HT station) (`net/mac80211/rc80211_minstrel_ht.c`, read at
//! [adc21867](https://github.com/torvalds/linux/blob/adc218676eef25575469234709c2d87185ca223a/net/mac80211/rc80211_minstrel_ht.c);
//! the file is GPL-2.0-only, so this is a reimplementation of what it does, not a copy; see also
//! docs/world-rate-control.md):
//!
//! - **Groups.** Rates are kept in groups of one modulation family, guard interval and width
//!   (HT20 long GI, HT20 short GI, HT40 ..., CCK, OFDM), in Linux's group order. A group is
//!   offered when both sides support it: the short-GI group only for a station whose HT
//!   capabilities set "Short GI for 20 MHz"; CCK beside HT only on hardware that sets
//!   `SUPPORTS_HT_CCK_RATES` (ath9k does); OFDM only for a station without HT.
//! - **Statistics.** Each rate counts attempts and successes. Every 50 ms (`update_interval`,
//!   checked when a transmission's status arrives) a rate that had attempts feeds its success
//!   ratio into a second-order low-pass filter (`minstrel_filter_avg_add`, coefficients
//!   0x1499 and -0x92e in 1/4096); one that never had any takes the best probability of the
//!   faster rates of its group that had, so an untried slower rate is assumed as good as the
//!   faster ones.
//! - **Throughput** of a rate: its probability (zero under 10 %, capped at 90 %) per time of an
//!   average 1200-byte frame (for HT its share of a 16-frame A-MPDU's symbols) plus its share of
//!   the PPDU overhead, by the average A-MPDU length, an EWMA of 96/128
//!   (`minstrel_ht_get_tp_avg`).
//! - **The rate table** is the four best throughputs and the best probability: with four
//!   hardware rates (ath9k `max_rates`), max_tp[0], max_tp[1], max_tp[2], max_prob. When
//!   nothing has a throughput, every entry is the lowest HT rate (HT MCS 0), which is also where
//!   a new station starts. max_prob is the most probable rate, or above 75 % the one of those
//!   with the best throughput; never a CCK rate while max_tp[0] is HT, never a faster rate less
//!   probable than max_tp[0].
//! - **Tries** per entry: as many as fit in a 6 ms segment with Minstrel's contention estimate
//!   (`minstrel_calc_retransmit`, CW 15 doubling to 1023), at most `max_rate_tries`; 2 under
//!   20 %; the fallback entries take the count computed with RTS/CTS.
//! - **Sampling.** Every 20 ms, and at once after each update, one frame goes at a sample rate
//!   with one try, the table's entries 1-3 behind it. Sample rates come in three kinds, taken
//!   in the order INC, JUMP, INC, JUMP, INC, SLOW: INC the slowest rate of each group faster
//!   than max_tp[0], JUMP a random rate of a group faster than every table rate, SLOW one
//!   between the table's fastest and slowest under 95 %. No rate slower than the table's
//!   slowest is ever sampled: a sudden fall is left to the statistics.
//! - **Sudden death**: when max_tp[0] (or max_tp[1]) has more than 30 attempts in the interval
//!   and under a quarter succeeded, it is replaced at once by the best rate of the next lower
//!   group with no more streams (`minstrel_downgrade_rate`); the group's own slower rates are
//!   not considered. With one stream that is a step from short GI to long GI, or nothing.
//!
//! The **vendor stepper** stands for rate control in firmware (the Broadcom guesses), whose rules
//! are not published: see [`super::profile::RateControl::Stepper`]. MediaTek's firmware and MAC
//! (the MT7915) are [`Agbs`]: a fallback per MPDU and a rate judged per interval.

use crate::air::Phy;
use crate::clock::SplitMix64;
use super::phy::{airtime_us, SIFS_US};

const UPDATE_US: u64 = 50_000;
const SAMPLE_US: u64 = 20_000;
const SEGMENT_US: u64 = 6_000;
/// Probabilities and averages are fractions of 4096 (`MINSTREL_SCALE` 12).
const ONE: u32 = 1 << 12;
const fn frac(n: u32, d: u32) -> u32 { (n << 12) / d }
/// The average A-MPDU's length is an EWMA keeping 96/128 of the old value (`EWMA_LEVEL`).
const EWMA_KEEP: i64 = 96;
/// The probability filter's coefficients in 1/4096: input, last output, the one before.
const FILTER_B: i64 = 0x1499;
const FILTER_C: i64 = -0x92e;
const FILTER_A: i64 = ONE as i64 - FILTER_B - FILTER_C;
/// Rates of a group (`MCS_GROUP_RATES`), sample rates per kind, sample table columns.
const GROUP_RATES: usize = 10;
const SAMPLE_RATES: usize = 5;
const SAMPLE_COLUMNS: usize = 10;
/// Minstrel's own contention estimate for the tries of a segment: CW 15 doubling to 1023.
const CW_MIN: u64 = 15;
const CW_MAX: u64 = 1023;
const SLOT_US: u64 = 9;

/// The rates an access point may use with a station, slowest first: CCK (in 2.4 GHz), then HE MCS 0 up to
/// what an HE station receives (one stream, 20 MHz, 0.8 µs guard interval: **guess** at what the
/// MT7915's firmware picks), else HT MCS 0-7 (one stream, 20 MHz, long guard interval) for an HT
/// station, else the OFDM rates. The vendor stepper's rate set.
pub fn rate_set(caps: StaCaps) -> Vec<Phy> {
    let mut v: Vec<Phy> = if caps.band5 { Vec::new() } else { [10u16, 20, 55, 110].iter().map(|&r| Phy::Dsss { rate_100kbps: r, short_preamble: false }).collect() };
    if let Some(max) = caps.he_mcs_max { v.extend((0..=max).map(|mcs| Phy::He { mcs, gi_ns: 800 })); }
    else if caps.ht { v.extend((0..8).map(|mcs| Phy::Ht { mcs, sgi: false, bw40: false })); }
    else { v.extend([6u8, 9, 12, 18, 24, 36, 48, 54].iter().map(|&mbps| Phy::Ofdm { mbps })); }
    // CCK 11 Mbit/s is faster than HT MCS 0 (6.5) and OFDM 6 and 9: order by what a full frame
    // moves per µs
    v.sort_by_key(|&p| airtime_us(p, 1538));
    v.reverse();
    v
}

/// What the access point and the station can both do, from the station's (re)association
/// request: HT at all, the MCS it receives (bit n for MCS n, one stream), short GI in 20 MHz,
/// the highest HE MCS when both do HE; and whether the access point is in 5 GHz (no CCK).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, emu_snap::Snap)]
pub struct StaCaps { pub ht: bool, pub mcs_mask: u8, pub sgi20: bool, pub he_mcs_max: Option<u8>, pub band5: bool }
impl StaCaps {
    /// An HT station with MCS 0-7 in 2.4 GHz.
    pub const HT: StaCaps = StaCaps { ht: true, mcs_mask: 0xff, sgi20: false, he_mcs_max: None, band5: false };
}

/// One stage of the multi-rate retry chain: an index into the rate set and its tries.
#[derive(Clone, Copy, Debug, PartialEq, Eq, emu_snap::Snap)]
pub struct Stage { pub rate: usize, pub tries: u32 }

/// A Minstrel group's kind, in Linux's group order (HT groups by width, then guard interval, then
/// streams; then CCK, then OFDM).
#[derive(Clone, Copy, Debug, PartialEq, Eq, emu_snap::Snap)]
enum GroupKind { Ht { sgi: bool, bw40: bool }, Cck, Ofdm }

#[derive(Clone, Debug, emu_snap::Snap)]
struct Group {
    kind: GroupKind,
    /// the flat rate index of each of the group's rates the station supports
    rates: [Option<usize>; GROUP_RATES],
    /// where the walk through the sample table is: column and index
    column: usize,
    index: usize,
    max_group_tp: [usize; 4],
    max_group_prob: usize,
}

#[derive(Clone, Copy, Debug, Default, emu_snap::Snap)]
struct Stats {
    attempts: u32, success: u32,
    /// all attempts and successes so far
    att_hist: u64, succ_hist: u64,
    /// the filtered probability and the filter's previous output
    prob: u32, prob_1: u32,
    retry_count: u32, retry_count_rts: u32, retry_updated: bool,
}

/// One kind of sample rates (INC, JUMP, SLOW): the group its search goes on from, the rates
/// waiting to be sampled.
#[derive(Clone, Copy, Debug, Default, emu_snap::Snap)]
struct SampleKind { group: usize, rates: [Option<usize>; SAMPLE_RATES] }
const INC: usize = 0;
const JUMP: usize = 1;
const SLOW: usize = 2;
/// The order in which sample kinds take turns (`minstrel_sample_seq`).
const SAMPLE_SEQ: [usize; 6] = [INC, JUMP, INC, JUMP, INC, SLOW];

#[derive(emu_snap::Snap)]
pub struct Minstrel {
    /// every rate of every group, flat; `group_of` and `idx_of` say where each is
    pub rates: Vec<Phy>,
    group_of: Vec<usize>,
    idx_of: Vec<usize>,
    /// the time of an average frame at each rate, ns (`minstrel_mcs_groups[].duration`)
    duration_ns: Vec<u64>,
    groups: Vec<Group>,
    stats: Vec<Stats>,
    pub max_tp: [usize; 4],
    pub max_prob: usize,
    max_rate_tries: u32,
    /// rates the hardware takes per frame (`hw->max_rates`)
    mrr_rates: usize,
    ht: bool,
    /// the rate table the hardware gets
    table: Vec<Stage>,
    last_update_us: u64,
    sample_time_us: u64,
    sample_seq: usize,
    sample: [SampleKind; 3],
    /// columns of a random permutation of a group's rate indices each (`sample_table`)
    sample_table: Vec<[u8; GROUP_RATES]>,
    /// the average A-MPDU length (1/4096) and this interval's PPDUs and MPDUs
    avg_ampdu: u32,
    ampdu_mpdus: u32,
    ampdu_ppdus: u32,
    /// per-PPDU overhead (µs): preamble, SIFS and ACK for HT; the ACK for CCK and OFDM; with
    /// RTS/CTS (`mi->overhead*`)
    overhead_us: u64, overhead_rts_us: u64, overhead_legacy_us: u64, overhead_legacy_rts_us: u64,
    /// the last chain leads with a sampled rate: its PPDU is a rate control probe, sent alone
    pub sampling: bool,
}

/// `ieee80211_frame_duration`: a frame of `len` bytes (without FCS) at `phy`, SIFS included.
fn frame_duration_us(phy: Phy, len: usize) -> u64 {
    // our airtime adds the 6 µs signal extension to ERP-OFDM, which mac80211 counts with SIFS
    SIFS_US + airtime_us(phy, len + 4)
}

impl Minstrel {
    /// The groups both sides support, the statistics empty, and the first update done: the
    /// table starts at the lowest rate, and sampling climbs from there.
    pub fn new(caps: StaCaps, max_rate_tries: u32, mrr_rates: usize, mut rng: SplitMix64, now_us: u64) -> Self {
        let mut kinds = Vec::new();
        if caps.ht {
            kinds.push(GroupKind::Ht { sgi: false, bw40: false });
            if caps.sgi20 { kinds.push(GroupKind::Ht { sgi: true, bw40: false }); }
        }
        // CCK only in 2.4 GHz (`minstrel_ht_update_cck`)
        if !caps.band5 { kinds.push(GroupKind::Cck); }
        if !caps.ht { kinds.push(GroupKind::Ofdm); }
        let (mut rates, mut group_of, mut idx_of, mut duration_ns, mut groups) = (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
        for &kind in &kinds {
            let g = groups.len();
            let mut slots = [None; GROUP_RATES];
            let members: Vec<(usize, Phy)> = match kind {
                GroupKind::Ht { sgi, bw40 } => (0..8u8).filter(|m| caps.mcs_mask & (1 << m) != 0).map(|mcs| (mcs as usize, Phy::Ht { mcs, sgi, bw40 })).collect(),
                GroupKind::Cck => [10u16, 20, 55, 110].iter().enumerate().map(|(i, &r)| (i, Phy::Dsss { rate_100kbps: r, short_preamble: false })).collect(),
                GroupKind::Ofdm => [6u8, 9, 12, 18, 24, 36, 48, 54].iter().enumerate().map(|(i, &mbps)| (i, Phy::Ofdm { mbps })).collect(),
            };
            for (i, phy) in members {
                slots[i] = Some(rates.len());
                rates.push(phy); group_of.push(g); idx_of.push(i); duration_ns.push(Self::duration(phy));
            }
            // a group the station supports none of is not offered
            if slots.iter().any(Option::is_some) { groups.push(Group { kind, rates: slots, column: 0, index: 0, max_group_tp: [0; 4], max_group_prob: 0 }); }
        }
        let ht = groups.iter().any(|g| matches!(g.kind, GroupKind::Ht { .. }));
        let sample_table = (0..SAMPLE_COLUMNS).map(|_| {
            let mut col: [u8; GROUP_RATES] = std::array::from_fn(|i| i as u8);
            for i in (1..GROUP_RATES).rev() { col.swap(i, rng.below(i as u64 + 1) as usize); }
            col
        }).collect();
        let ofdm6 = Phy::Ofdm { mbps: 6 };
        let ack = frame_duration_us(ofdm6, 10);
        let overhead_us = frame_duration_us(ofdm6, 0) + ack;
        // the station's lowest rate answers legacy frames: 1 Mbit/s, long preamble
        let ack_legacy = frame_duration_us(Phy::Dsss { rate_100kbps: 10, short_preamble: false }, 10);
        let n = rates.len();
        let mut m = Minstrel {
            rates, group_of, idx_of, duration_ns, groups, stats: vec![Stats::default(); n], max_tp: [0; 4], max_prob: 0,
            max_rate_tries, mrr_rates, ht, table: Vec::new(), last_update_us: now_us, sample_time_us: now_us, sample_seq: 0,
            sample: [SampleKind::default(); 3], sample_table, avg_ampdu: ONE, ampdu_mpdus: 0, ampdu_ppdus: 0,
            overhead_us, overhead_rts_us: overhead_us + 2 * ack, overhead_legacy_us: ack_legacy, overhead_legacy_rts_us: 3 * ack_legacy,
            sampling: false,
        };
        m.update_stats(now_us);
        m.update_rates();
        m
    }

    /// The time of an average frame (1200 bytes) at `phy`, ns: for HT its share of the data
    /// symbols of an A-MPDU of 16 (the preamble is overhead); for CCK and OFDM the whole frame,
    /// preamble and SIFS included, as Minstrel's duration tables have them.
    fn duration(phy: Phy) -> u64 {
        const AVG_PKT: u64 = 1200;
        const AVG_AMPDU: u64 = 16;
        match phy {
            Phy::Ht { mcs, sgi, bw40 } => {
                let ndbps = super::phy::ht_ndbps(mcs, bw40);
                let nsym = (AVG_PKT * AVG_AMPDU * 8).div_ceil(ndbps);
                nsym * if sgi { 3600 } else { 4000 } / AVG_AMPDU
            }
            Phy::Dsss { rate_100kbps, .. } => 1000 * (SIFS_US + 192 + 8 * (AVG_PKT + 4) * 10 / rate_100kbps as u64),
            Phy::Ofdm { mbps } => 1000 * (16 + 16 + 4 + 4 * ((16 + 8 * (AVG_PKT + 4) + 6) / (4 * mbps as u64))),
            Phy::He { .. } => unreachable!("Minstrel-HT has no HE groups"),
        }
    }

    fn legacy(&self, i: usize) -> bool { !matches!(self.groups[self.group_of[i]].kind, GroupKind::Ht { .. }) }
    fn prob(&self, i: usize) -> u32 { self.stats[i].prob }
    /// The lowest supported rate of group `g` (Linux's `MI_RATE(group, 0)`).
    fn group_base(&self, g: usize) -> usize { self.groups[g].rates.iter().flatten().copied().next().expect("a group has rates") }

    /// The average A-MPDU length for throughput and tries.
    fn avg_ampdu_len(&self) -> u64 {
        if self.avg_ampdu != 0 { return (self.avg_ampdu >> 12) as u64; }
        if self.legacy(self.max_tp[0]) { return 1; }
        match self.duration_ns[self.max_tp[0]] { d if d > 400_000 => 2, d if d > 250_000 => 4, d if d > 150_000 => 8, _ => 16 }
    }
    /// Throughput of rate `i` at probability `prob`, in Minstrel's units (frames per 10 ms).
    fn tp_at(&self, i: usize, prob: u32) -> u64 {
        if prob < frac(10, 100) { return 0; }
        let (overhead, ampdu) = if self.legacy(i) { (self.overhead_legacy_us, 1) } else { (self.overhead_us, self.avg_ampdu_len().max(1)) };
        let nsecs = 1000 * overhead / ampdu + self.duration_ns[i];
        let prob = prob.min(frac(90, 100)) as u64;
        (100 * (prob * 1_000_000 / nsecs)) >> 12
    }
    fn tp(&self, i: usize) -> u64 { self.tp_at(i, self.prob(i)) }

    /// Put rate `i` into a list sorted by throughput, then probability (`minstrel_ht_sort_best_tp_rates`).
    fn sort_into(&self, list: &mut [usize; 4], i: usize) {
        let (tp, prob) = (self.tp(i), self.prob(i));
        let mut j = 4;
        while j > 0 {
            let other = list[j - 1];
            let (otp, oprob) = (self.tp(other), self.prob(other));
            if tp < otp || (tp == otp && prob <= oprob) { break; }
            j -= 1;
        }
        if j < 4 {
            list.copy_within(j..3, j + 1);
            list[j] = i;
        }
    }

    /// Consider rate `i` for the most probable rate overall (`dest`) and of its group.
    fn best_prob(&mut self, dest: &mut usize, i: usize) {
        let g = self.group_of[i];
        let (dest_prob, dest_tp) = (self.prob(*dest), self.tp(*dest));
        let top = self.max_tp[0];
        // a CCK rate does not aggregate: not while the best throughput is HT
        if self.legacy(i) && !self.legacy(top) { return; }
        // a rate faster than the best throughput but less probable
        if self.duration_ns[top] > self.duration_ns[i] && self.prob(i) < self.prob(top) { return; }
        let gp = self.groups[g].max_group_prob;
        if self.prob(i) > frac(75, 100) {
            let tp = self.tp(i);
            if tp > dest_tp { *dest = i; }
            if tp > self.tp(gp) { self.groups[g].max_group_prob = i; }
        } else {
            if self.prob(i) > dest_prob { *dest = i; }
            if self.prob(i) > self.prob(gp) { self.groups[g].max_group_prob = i; }
        }
    }

    /// The interval's counts into the probability (`minstrel_ht_calc_rate_stats`).
    fn calc_rate_stats(s: &mut Stats) {
        if s.attempts > 0 {
            let input = (frac(1, 1) as u64 * s.success as u64 / s.attempts as u64).max(1) as i64;
            let (y1, y2) = (s.prob as i64, s.prob_1 as i64);
            let y = if y1 == 0 { input } else {
                let v = (FILTER_A * input + FILTER_B * y1 + FILTER_C * y2) >> 12;
                if v > ONE as i64 { ONE as i64 } else if v < 0 { 1 } else { v }
            };
            s.prob_1 = y1 as u32;
            s.prob = y as u32;
            s.att_hist += s.attempts as u64;
            s.succ_hist += s.success as u64;
        }
        s.attempts = 0;
        s.success = 0;
    }

    /// The update (`minstrel_ht_update_stats`): probabilities, the best rates, the sample rates.
    fn update_stats(&mut self, now_us: u64) {
        if self.ampdu_ppdus > 0 {
            let new = (self.ampdu_mpdus as i64) * ONE as i64 / self.ampdu_ppdus as i64;
            let old = self.avg_ampdu as i64;
            self.avg_ampdu = (old + (128 - EWMA_KEEP) * (new - old) / 128) as u32;
            self.ampdu_mpdus = 0;
            self.ampdu_ppdus = 0;
        }
        let cck = self.groups.iter().position(|g| g.kind == GroupKind::Cck);
        let ofdm = self.groups.iter().position(|g| g.kind == GroupKind::Ofdm);
        let legacy_base = self.group_base(cck.or(ofdm).unwrap_or(0));
        // the lowest HT rate when the station has HT: what everything starts from and falls to
        let mcs_base = if self.ht { self.group_base(0) } else { self.group_base(cck.or(ofdm).unwrap_or(0)) };
        let mut tmp_legacy = [legacy_base; 4];
        let mut tmp_mcs = [mcs_base; 4];
        for g in 0..self.groups.len() {
            let mut tmp_group = [self.group_base(g); 4];
            let into_legacy = self.groups[g].kind == GroupKind::Cck && self.ht;
            let mut last_prob = 0;
            for idx in (0..GROUP_RATES).rev() {
                let Some(i) = self.groups[g].rates[idx] else { continue };
                let s = &mut self.stats[i];
                s.retry_updated = false;
                Self::calc_rate_stats(s);
                // an untried rate is taken to be as good as the faster ones of its group
                if s.att_hist > 0 { last_prob = last_prob.max(s.prob); } else { s.prob = s.prob.max(last_prob); }
                if self.tp(i) == 0 { continue; }
                if into_legacy { self.sort_into(&mut tmp_legacy, i); } else { self.sort_into(&mut tmp_mcs, i); }
                self.sort_into(&mut tmp_group, i);
            }
            self.groups[g].max_group_tp = tmp_group;
        }
        // CCK joins the list only when its best beats the best HT rate
        if self.tp(tmp_legacy[0]) > self.tp(tmp_mcs[0]) {
            for r in tmp_legacy { self.sort_into(&mut tmp_mcs, r); }
        }
        self.max_tp = tmp_mcs;
        let mut max_prob = mcs_base;
        for g in 0..self.groups.len() {
            self.groups[g].max_group_prob = self.group_base(g);
            for idx in 0..GROUP_RATES {
                if let Some(i) = self.groups[g].rates[idx] { self.best_prob(&mut max_prob, i); }
            }
        }
        self.max_prob = max_prob;
        // (Linux then prefers a max_prob with fewer streams; one stream here)
        self.refill_sample_rates();
        self.last_update_us = now_us;
        self.sample_time_us = now_us;
    }

    /// The first supported rate of group `g` faster than `max_ns` per frame.
    fn group_min_rate_offset(&self, g: usize, max_ns: u64) -> Option<usize> {
        (0..GROUP_RATES).find(|&idx| self.groups[g].rates[idx].is_some_and(|i| self.duration_ns[i] < max_ns))
    }
    fn is_sample(&self, kind: usize, i: usize) -> bool {
        self.sample[kind].rates.iter().take_while(|r| r.is_some()).any(|&r| r == Some(i))
    }
    /// Drop the sample rates of a kind that no longer fit the table, keep the others at the
    /// front, and return where new ones go (`minstrel_ht_move_sample_rates`). As in Linux, a
    /// kept rate already in place is not counted, so the next kept one takes its place.
    fn move_sample_rates(&mut self, kind: usize, fast_ns: u64, slow_ns: u64) -> usize {
        let mut j = 0;
        for i in 0..SAMPLE_RATES {
            let Some(r) = self.sample[kind].rates[i] else { continue };
            let d = self.duration_ns[r];
            let valid = if kind == SLOW { d > fast_ns && d < slow_ns } else { d < fast_ns };
            if !valid { self.sample[kind].rates[i] = None; continue; }
            if i == j { continue; }
            self.sample[kind].rates[j] = Some(r);
            j += 1;
            self.sample[kind].rates[i] = None;
        }
        j
    }
    /// INC: going round the groups, the slowest rate of the next group that is faster than
    /// max_tp[0] and not waiting yet.
    fn next_inc_rate(&mut self, tp_ns: u64) -> Option<usize> {
        let n = self.groups.len();
        let mut g = self.sample[INC].group;
        let mut found = None;
        for _ in 0..n {
            g = (g + 1) % n;
            let Some(idx) = self.group_min_rate_offset(g, tp_ns) else { continue };
            let i = self.groups[g].rates[idx].expect("supported");
            if !self.is_sample(INC, i) { found = Some(i); break; }
        }
        self.sample[INC].group = g;
        found
    }
    /// The next rate of group `g` along its walk through the sample table, at or above index
    /// `offset`.
    fn next_group_sample_rate(&mut self, g: usize, offset: usize) -> Option<usize> {
        for _ in 0..GROUP_RATES {
            let grp = &mut self.groups[g];
            let idx = self.sample_table[grp.column][grp.index] as usize;
            grp.index += 1;
            if grp.index >= GROUP_RATES {
                grp.index = 0;
                grp.column = (grp.column + 1) % SAMPLE_COLUMNS;
            }
            if idx < offset { continue; }
            if let Some(i) = grp.rates[idx] { return Some(i); }
        }
        None
    }
    /// JUMP: a random rate of the next group, faster than the whole table; slower ones found on
    /// the way (but faster than the table's slowest, under 95 %) fill SLOW while it has room.
    fn next_jump_rate(&mut self, fast_ns: u64, slow_ns: u64, slow_ofs: &mut usize) -> Option<usize> {
        let n = self.groups.len();
        let mut max_ns = if *slow_ofs >= SAMPLE_RATES { fast_ns } else { slow_ns };
        let mut g = self.sample[JUMP].group;
        let mut found = None;
        for _ in 0..n {
            g = (g + 1) % n;
            let Some(offset) = self.group_min_rate_offset(g, max_ns) else { continue };
            let Some(i) = self.next_group_sample_rate(g, offset) else { continue };
            let d = self.duration_ns[i];
            let kind = if d < fast_ns { JUMP } else { SLOW };
            if self.is_sample(kind, i) { continue; }
            if kind == JUMP { found = Some(i); break; }
            if *slow_ofs >= SAMPLE_RATES || d >= slow_ns || self.prob(i) > frac(95, 100) { continue; }
            self.sample[SLOW].rates[*slow_ofs] = Some(i);
            *slow_ofs += 1;
            if *slow_ofs >= SAMPLE_RATES { max_ns = fast_ns; }
        }
        self.sample[JUMP].group = g;
        found
    }
    /// New sample rates for the table just chosen (`minstrel_ht_refill_sample_rates`).
    fn refill_sample_rates(&mut self) {
        let d = |i: usize| self.duration_ns[i];
        let (prob_ns, tp_ns, tp2_ns) = (d(self.max_prob), d(self.max_tp[0]), d(self.max_tp[1]));
        let fast_ns = tp_ns.min(tp2_ns).min(prob_ns);
        let slow_ns = tp_ns.max(tp2_ns).max(prob_ns);
        let mut i = self.move_sample_rates(INC, fast_ns, slow_ns);
        while i < SAMPLE_RATES {
            let Some(r) = self.next_inc_rate(tp_ns) else { break };
            self.sample[INC].rates[i] = Some(r);
            i += 1;
        }
        let mut i = self.move_sample_rates(JUMP, fast_ns, slow_ns);
        let mut j = self.move_sample_rates(SLOW, fast_ns, slow_ns);
        while i < SAMPLE_RATES {
            let Some(r) = self.next_jump_rate(fast_ns, slow_ns, &mut j) else { break };
            self.sample[JUMP].rates[i] = Some(r);
            i += 1;
        }
    }

    /// The tries of rate `i` that fit the segment, without and with RTS/CTS
    /// (`minstrel_calc_retransmit`).
    fn calc_retransmit(&mut self, i: usize) {
        if self.prob(i) < frac(1, 10) {
            let s = &mut self.stats[i];
            s.retry_count = 1; s.retry_count_rts = 1;
            return;
        }
        let ampdu = self.avg_ampdu_len();
        let data = self.duration_ns[i] * ampdu / 1000;
        let (ovh, ovh_rts) = if self.legacy(i) { (self.overhead_legacy_us, self.overhead_legacy_rts_us) } else { (self.overhead_us, self.overhead_rts_us) };
        let mut cw = CW_MIN;
        let contention = |cw: &mut u64| { let c = SLOT_US * *cw / 2; *cw = (2 * *cw + 1).min(CW_MAX); c };
        let first_two = contention(&mut cw) + contention(&mut cw);
        let (mut t, mut t_rts) = (first_two + 2 * (ovh + data), first_two + 2 * (ovh_rts + data));
        let (mut count, mut count_rts) = (2, 2);
        loop {
            let c = contention(&mut cw);
            t += c + ovh + data;
            t_rts += c + ovh_rts + data;
            if t_rts < SEGMENT_US { count_rts += 1; }
            if t >= SEGMENT_US { break; }
            count += 1;
            if count >= self.max_rate_tries { break; }
        }
        let s = &mut self.stats[i];
        s.retry_count = count; s.retry_count_rts = count_rts; s.retry_updated = true;
    }
    /// Table entry `offset` at rate `i` (`minstrel_ht_set_rate`): fallbacks use RTS/CTS.
    fn set_rate(&mut self, offset: usize, i: usize) -> Stage {
        if !self.stats[i].retry_updated { self.calc_retransmit(i); }
        let s = self.stats[i];
        let (count, count_rts) = if s.prob < frac(20, 100) || s.retry_count == 0 { (2, 2) } else { (s.retry_count, s.retry_count_rts) };
        Stage { rate: i, tries: if offset > 0 { count_rts } else { count } }
    }
    /// The rate table (`minstrel_ht_update_rates`): max_tp[0..], one entry kept for max_prob.
    fn update_rates(&mut self) {
        let max_rates = self.mrr_rates.clamp(1, 4);
        let mut table = vec![self.set_rate(0, self.max_tp[0])];
        for k in 1..max_rates.saturating_sub(1) { table.push(self.set_rate(k, self.max_tp[k])); }
        if table.len() < max_rates { let k = table.len(); table.push(self.set_rate(k, self.max_prob)); }
        self.table = table;
    }

    /// The retry chain for the next PPDU at `now_us` (`minstrel_ht_get_rate` and mac80211's
    /// `rate_control_fill_sta_table`): the table, or once the sample time has come a sample rate
    /// with one try in its first entry.
    pub fn chain(&mut self, now_us: u64) -> Vec<Stage> {
        self.sampling = false;
        if now_us >= self.sample_time_us {
            self.sample_time_us = now_us + SAMPLE_US;
            let kind = if self.mrr_rates > 1 { let k = SAMPLE_SEQ[self.sample_seq]; self.sample_seq = (self.sample_seq + 1) % SAMPLE_SEQ.len(); k } else { INC };
            let taken = self.sample[kind].rates.iter_mut().find(|r| r.is_some()).and_then(Option::take);
            if let Some(i) = taken {
                self.sampling = true;
                let mut chain = vec![Stage { rate: i, tries: 1 }];
                chain.extend(self.table.iter().skip(1).copied());
                return chain;
            }
        }
        self.table.clone()
    }

    /// Replace max_tp[k] by the best of the next lower group (`minstrel_downgrade_rate`).
    fn downgrade(&mut self, k: usize) {
        let g = self.group_of[self.max_tp[k]];
        if g > 0 { self.max_tp[k] = self.groups[g - 1].max_group_tp[k]; }
    }

    /// The status of a PPDU (`minstrel_ht_tx_status`): `used` the entries tried and how many
    /// times, `acked` the MPDUs acknowledged at the last of them, out of `ampdu_len`.
    pub fn tx_status(&mut self, used: &[Stage], acked: u32, ampdu_len: u32, now_us: u64) {
        self.ampdu_ppdus += 1;
        self.ampdu_mpdus += ampdu_len;
        for (k, st) in used.iter().enumerate() {
            let s = &mut self.stats[st.rate];
            s.attempts += st.tries * ampdu_len;
            if k + 1 == used.len() { s.success += acked; }
        }
        let mut update = false;
        if self.mrr_rates > 1 {
            for k in 0..2 {
                let s = self.stats[self.max_tp[k]];
                if s.attempts > 30 && s.success < s.attempts / 4 { self.downgrade(k); update = true; }
            }
        }
        if now_us > self.last_update_us + UPDATE_US {
            update = true;
            self.update_stats(now_us);
        }
        if update { self.update_rates(); }
    }

    pub fn probability(&self, i: usize) -> Option<f64> { (self.stats[i].att_hist > 0).then(|| self.stats[i].prob as f64 / ONE as f64) }
}

/// The vendor model: one current rate, stepped by its packet error rate.
///
/// It hears one status per aggregate, once the hardware is done with the aggregate's series
/// (acknowledged, or every try used), so `fail_ppdus` counts aggregates that failed through
/// their whole series. The packet error rate is counted over windows of `up_after_us`: a window
/// starts when the rate changes and when one ends without a step up, so that a rate kept for a
/// long time (the top one, which cannot step up) still steps down on a burst of losses.
#[derive(emu_snap::Snap)]
pub struct Stepper {
    pub rates: Vec<Phy>,
    pub current: usize,
    fail_ppdus: u32, per_down: f64, per_up: f64, up_after_us: u64, mrr_rates: usize, max_rate_tries: u32,
    /// failed aggregates in a row; MPDUs sent and lost in the window, and when it began
    failed_run: u32, sent: u32, lost: u32, since_us: u64,
}

impl Stepper {
    #[allow(clippy::too_many_arguments)]
    pub fn new(rates: Vec<Phy>, fail_ppdus: u32, per_down: f64, per_up: f64, up_after_us: u64, mrr_rates: usize, max_rate_tries: u32, now_us: u64) -> Self {
        let current = rates.len() - 1;
        Stepper { rates, current, fail_ppdus, per_down, per_up, up_after_us, mrr_rates, max_rate_tries, failed_run: 0, sent: 0, lost: 0, since_us: now_us }
    }
    /// The hardware's series: the profile's `mrr_rates` rates from the current one down, each
    /// with `max_rate_tries` tries (which rates the firmware puts in its table is a **guess**:
    /// neighbouring ones)
    pub fn chain(&mut self) -> Vec<Stage> {
        (0..self.mrr_rates.max(1)).filter_map(|k| self.current.checked_sub(k)).map(|rate| Stage { rate, tries: self.max_rate_tries }).collect()
    }
    fn set(&mut self, i: usize, now_us: u64) { self.current = i; self.failed_run = 0; self.sent = 0; self.lost = 0; self.since_us = now_us; }
    /// What the aggregate did at the current rate (the series' first entry): its tries there,
    /// and whether the MPDUs were acknowledged there.
    pub fn tx_status(&mut self, used: &[Stage], acked: u32, ampdu_len: u32, now_us: u64) {
        let Some(first) = used.first() else { return };
        if first.rate != self.current { return; }
        let acked_here = if used.len() == 1 { acked } else { 0 };
        let mpdus = if acked_here > 0 { ampdu_len } else { first.tries * ampdu_len };
        self.sent += mpdus; self.lost += mpdus - acked_here;
        self.failed_run = if acked_here == 0 { self.failed_run + 1 } else { 0 };
        let per = self.lost as f64 / self.sent.max(1) as f64;
        if self.current > 0 && (self.failed_run >= self.fail_ppdus || (self.sent >= 10 && per > self.per_down)) {
            self.set(self.current - 1, now_us);
        } else if now_us.saturating_sub(self.since_us) >= self.up_after_us {
            if self.current + 1 < self.rates.len() && per < self.per_up { self.set(self.current + 1, now_us); }
            else { self.sent = 0; self.lost = 0; self.since_us = now_us; }
        }
    }
}

/// The rates MediaTek's firmware climbs and falls along for a station, slowest first: CCK 1 Mbit/s
/// (in 2.4 GHz), OFDM 6 Mbit/s, then HE MCS 0 up to what an HE station receives (0.8 µs guard
/// interval), else HT MCS 0-7 (one stream, 20 MHz, the short guard interval where the station
/// offers it: mt76 hands the firmware the station's short GI, `mt7915_mcu_sta_rate_ctrl_tlv`),
/// else the other OFDM rates. MicroStation's capture of the Keenetic saw data from it at 1, 6,
/// 6.5, 7.2, 13 and 14.4 Mbit/s and never at 2, 5.5, 11 or the other OFDM rates, in falls and
/// in climbs alike; the firmware's own table (`RateSwitchTableAGBS*` in mt_wifi, declared only)
/// is not public, so the HE rates and everything above MCS 1 are a **guess**.
pub fn mediatek_rate_set(caps: StaCaps) -> Vec<Phy> {
    let mut v: Vec<Phy> = if caps.band5 { Vec::new() } else { vec![Phy::Dsss { rate_100kbps: 10, short_preamble: false }] };
    v.push(Phy::Ofdm { mbps: 6 });
    if let Some(max) = caps.he_mcs_max { v.extend((0..=max).map(|mcs| Phy::He { mcs, gi_ns: 800 })); }
    else if caps.ht { v.extend((0..8).map(|mcs| Phy::Ht { mcs, sgi: caps.sgi20, bw40: false })); }
    else { v.extend([9u8, 12, 18, 24, 36, 48, 54].iter().map(|&mbps| Phy::Ofdm { mbps })); }
    v
}

/// MediaTek's MAC and firmware (the MT7915 of `openwrt-mt7915` and the Keenetic): the rate the
/// firmware has chosen for the station, and the fallback the hardware takes per MPDU from it.
///
/// **The hardware's fallback.** Every MPDU carries its own count of transmissions, 15 for a
/// frame that wants an ACK (`MT_TXD3_REM_TX_COUNT` 15 in mt76's `mt76_connac2_mac_write_txwi`,
/// `MT_TX_LONG_RETRY` 0x0f in MediaTek's own driver), counted alike in an A-MPDU and alone. Its
/// n-th transmission goes at the n-th entry of the station's rate table, which the firmware
/// writes from the chosen rate (mt_wifi's `MtAsicMcsLutUpdateCoreAGBS` writes eight rates, the
/// first the chosen one and the rest a row of a fallback table, `HwFallbackTableBGN1SS` for one
/// stream in 2.4 GHz, whose values are not public). The entries here are what MicroStation's
/// capture of the Keenetic shows a held frame go through: MCS 0 within the first 2-4 unanswered
/// A-MPDU attempts (the first entries, at rates the sniffer could not decode: the chosen rate for
/// [`MTK_START_TRIES`] tries is a **guess**), three A-MPDU attempts at MCS 0 (short GI), then the
/// frame alone at OFDM 6 Mbit/s twice and at CCK 1 Mbit/s for the rest. No entry is faster than
/// the chosen rate.
///
/// **The firmware's rate** (MediaTek's AGBS rate adaptation, `RATE_ALG_AGBS` 4, which mt76 selects
/// with `algo` 4 in `mt7915_mcu_bss_ra_tlv`; the algorithm runs in the firmware, mt76 and mt_wifi
/// only configure it) is judged per interval: 500 ms, and 100 ms after a change (the quick
/// interval: `interval` 500 and `fast_interval` 100 in the same function, `DEF_RA_TIME_INTRVAL`
/// and `DEF_QUICK_RA_TIME_INTERVAL` in mt_wifi's `ra_ctrl.h`): one rate down when more than `per_down` of the MPDU transmissions of the
/// interval failed, one up when fewer than `per_up` did (both **guesses**: the thresholds are the
/// firmware table's `TrainDown`/`TrainUp`). And when the hardware delivers a frame at an entry
/// below the chosen rate, the next frames start there: in the capture a frame delivered at
/// 1 Mbit/s after a held ring is followed by the next ones at 1 Mbit/s at once, and the access
/// point stays at legacy rates tens to hundreds of ms after the release (inferred from the
/// capture; AGBS's quick response is not public). So after a fall the rate climbs back one step
/// per quick interval.
#[derive(emu_snap::Snap)]
pub struct Agbs {
    pub rates: Vec<Phy>,
    pub current: usize,
    /// the fallback entries in `rates`: MCS 0, OFDM 6 and the lowest rate
    mcs0: usize, ofdm6: usize, lowest: usize,
    per_down: f64, per_up: f64, interval_us: u64, quick_us: u64,
    /// MPDU transmissions and failures in the interval, when it began, and whether the rate
    /// changed then (a quick interval)
    sent: u32, lost: u32, since_us: u64, quick: bool,
}

/// Transmissions of an MPDU at the firmware's chosen rate before its table falls to MCS 0:
/// **guess** within the capture's 2-4.
pub const MTK_START_TRIES: u32 = 3;
/// Then MCS 0 (three A-MPDU attempts in the capture) and OFDM 6 Mbit/s (two single frames); the
/// lowest rate takes the rest of the frame's count.
pub const MTK_MCS0_TRIES: u32 = 3;
pub const MTK_OFDM6_TRIES: u32 = 2;

impl Agbs {
    pub fn new(rates: Vec<Phy>, per_down: f64, per_up: f64, interval_us: u64, quick_us: u64, now_us: u64) -> Self {
        let ofdm6 = rates.iter().position(|&p| p == Phy::Ofdm { mbps: 6 }).unwrap_or(0);
        // the slowest rate of the top family (HT or HE MCS 0; OFDM 6 for a station without HT)
        let mcs0 = rates.iter().position(|p| matches!(p, Phy::Ht { .. } | Phy::He { .. })).unwrap_or(ofdm6);
        Agbs { current: rates.len() - 1, rates, mcs0, ofdm6, lowest: 0, per_down, per_up, interval_us, quick_us, sent: 0, lost: 0, since_us: now_us, quick: false }
    }
    /// The rate of an MPDU's transmission after `tries` earlier ones: its entry of the table.
    pub fn entry(&self, tries: u32) -> usize {
        let table = if tries < MTK_START_TRIES { self.current }
            else if tries < MTK_START_TRIES + MTK_MCS0_TRIES { self.mcs0 }
            else if tries < MTK_START_TRIES + MTK_MCS0_TRIES + MTK_OFDM6_TRIES { self.ofdm6 }
            else { self.lowest };
        table.min(self.current)
    }
    fn set(&mut self, i: usize, now_us: u64) { self.current = i; self.sent = 0; self.lost = 0; self.since_us = now_us; self.quick = true; }
    /// A PPDU of `mpdus` MPDUs went at `rate` and `acked` of them were acknowledged.
    pub fn tx_status(&mut self, rate: usize, mpdus: u32, acked: u32, now_us: u64) {
        self.sent += mpdus; self.lost += mpdus - acked;
        if acked > 0 && rate < self.current { self.set(rate, now_us); return; }
        let interval = if self.quick { self.quick_us } else { self.interval_us };
        if now_us.saturating_sub(self.since_us) < interval { return; }
        let per = self.lost as f64 / self.sent.max(1) as f64;
        if per > self.per_down && self.current > 0 { self.set(self.current - 1, now_us); }
        else if per < self.per_up && self.current + 1 < self.rates.len() { self.set(self.current + 1, now_us); }
        else { self.sent = 0; self.lost = 0; self.since_us = now_us; self.quick = false; }
    }
}

/// The access point's rate control for one station.
#[derive(emu_snap::Snap)]
pub enum RateCtl { Minstrel(Minstrel), Stepper(Stepper), Agbs(Agbs), Fixed(Vec<Phy>) }

impl RateCtl {
    pub fn rates(&self) -> &[Phy] {
        match self { RateCtl::Minstrel(m) => &m.rates, RateCtl::Stepper(s) => &s.rates, RateCtl::Agbs(a) => &a.rates, RateCtl::Fixed(r) => r }
    }
    pub fn chain(&mut self, now_us: u64, max_rate_tries: u32) -> Vec<Stage> {
        match self {
            RateCtl::Minstrel(m) => m.chain(now_us),
            RateCtl::Stepper(s) => s.chain(),
            RateCtl::Agbs(a) => vec![Stage { rate: a.entry(0), tries: 1 }],
            RateCtl::Fixed(_) => vec![Stage { rate: 0, tries: max_rate_tries }],
        }
    }
    /// A PPDU's status: the entries of its chain tried and how often, the MPDUs acknowledged at
    /// the last, of `ampdu_len`.
    pub fn tx_status(&mut self, used: &[Stage], acked: u32, ampdu_len: u32, now_us: u64) {
        match self {
            RateCtl::Minstrel(m) => m.tx_status(used, acked, ampdu_len, now_us),
            RateCtl::Stepper(s) => s.tx_status(used, acked, ampdu_len, now_us),
            RateCtl::Agbs(a) => if let Some(last) = used.last() { a.tx_status(last.rate, ampdu_len, acked, now_us) },
            RateCtl::Fixed(_) => {}
        }
    }
    /// The rate data goes at now (the chain's first stage), for the report.
    pub fn current(&self) -> Phy {
        match self { RateCtl::Minstrel(m) => m.rates[m.max_tp[0]], RateCtl::Stepper(s) => s.rates[s.current], RateCtl::Agbs(a) => a.rates[a.current], RateCtl::Fixed(r) => r[0] }
    }
    /// Where a MAC with a series per MPDU (MediaTek's) sends an MPDU's transmission after `tries`
    /// earlier ones: its entry of the firmware's table, or the fixed rate. None for the rate
    /// controls that hand the hardware a series per aggregate.
    pub fn mpdu_rate(&self, tries: u32) -> Option<usize> {
        match self { RateCtl::Agbs(a) => Some(a.entry(tries)), RateCtl::Fixed(_) => Some(0), _ => None }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ESP32: StaCaps = StaCaps { sgi20: true, ..StaCaps::HT };
    fn minstrel() -> Minstrel { Minstrel::new(ESP32, 10, 4, SplitMix64::new(1), 0) }
    fn ht(mcs: u8, sgi: bool) -> Phy { Phy::Ht { mcs, sgi, bw40: false } }
    fn index(m: &Minstrel, phy: Phy) -> usize { m.rates.iter().position(|&p| p == phy).unwrap() }

    /// One PPDU of `ampdu` MPDUs along the chain at `now`: each try at a rate `works` accepts
    /// succeeds, the others fail; the status goes back as the driver reports it.
    fn send(m: &mut Minstrel, now: u64, ampdu: u32, works: &dyn Fn(Phy) -> bool) -> Option<Phy> {
        let chain = m.chain(now);
        let mut used = Vec::new();
        for st in &chain {
            let ok = works(m.rates[st.rate]);
            used.push(Stage { rate: st.rate, tries: if ok { 1 } else { st.tries } });
            if ok { m.tx_status(&used, ampdu, ampdu, now); return Some(m.rates[st.rate]); }
        }
        m.tx_status(&used, 0, ampdu, now);
        None
    }

    #[test]
    fn the_groups_follow_the_stations_capabilities_and_linux_order() {
        let m = minstrel();
        assert_eq!(m.rates.len(), 8 + 8 + 4, "HT20 long GI, HT20 short GI, CCK");
        assert_eq!(m.rates[0], ht(0, false));
        assert_eq!(m.rates[8], ht(0, true));
        assert_eq!(m.rates[16], Phy::Dsss { rate_100kbps: 10, short_preamble: false });
        let no_sgi = Minstrel::new(StaCaps { sgi20: false, ..ESP32 }, 10, 4, SplitMix64::new(1), 0);
        assert_eq!(no_sgi.rates.len(), 12);
        let legacy = Minstrel::new(StaCaps::default(), 10, 4, SplitMix64::new(1), 0);
        let he = rate_set(StaCaps { he_mcs_max: Some(9), ..ESP32 });
        assert_eq!(he.last(), Some(&Phy::He { mcs: 9, gi_ns: 800 }), "the stepper gives an HE station HE rates");
        assert!(legacy.rates.iter().all(|p| !matches!(p, Phy::Ht { .. })) && legacy.rates.len() == 12, "CCK and OFDM");
    }

    #[test]
    fn a_new_station_starts_at_mcs0_and_sampling_climbs_to_the_top() {
        let mut m = minstrel();
        assert_eq!(m.rates[m.max_tp[0]], ht(0, false));
        assert_eq!(m.table.len(), 4);
        assert!(m.table.iter().all(|s| s.rate == m.max_tp[0] && s.tries == 2), "nothing known: MCS 0, two tries each");
        let mut t = 0;
        while t < 1_000_000 { send(&mut m, t, 8, &|_| true); t += 1_000; }
        assert_eq!(m.rates[m.max_tp[0]], ht(7, true), "72.2 Mbit/s when everything works");
        assert!(m.table[0].tries > 2 && m.table[0].tries <= 10);
    }

    #[test]
    fn probabilities_go_through_the_second_order_filter_in_intervals_with_attempts() {
        let mut m = minstrel();
        let i = index(&m, ht(3, false));
        m.tx_status(&[Stage { rate: i, tries: 1 }], 1, 1, 1_000);
        m.tx_status(&[], 0, 1, 51_001);                         // the update: 1/1 -> 100 %
        assert_eq!(m.stats[i].prob, ONE);
        m.tx_status(&[], 0, 1, 102_002);                        // no attempts: unchanged
        assert_eq!(m.stats[i].prob, ONE);
        // failures (the input is 1, not 0): with the filter's older output still 0 the first
        // stays clamped at 4096; then (1173 + 5273 * 4096 - 2350 * 4096) >> 12 = 2923, 1413, 142
        let mut expect = [4096u32, 2923, 1413, 142].into_iter();
        let mut t = 102_002;
        for _ in 0..4 {
            m.tx_status(&[Stage { rate: i, tries: 1 }], 0, 1, t + 1);
            t += 51_000;
            m.tx_status(&[], 0, 1, t);
            assert_eq!(m.stats[i].prob, expect.next().unwrap());
        }
    }

    #[test]
    fn untried_slower_rates_are_taken_as_good_as_the_faster_ones() {
        let mut m = minstrel();
        let top = index(&m, ht(7, false));
        m.tx_status(&[Stage { rate: top, tries: 1 }], 1, 1, 1_000);
        m.tx_status(&[], 0, 1, 51_001);
        for mcs in 0..7 { assert_eq!(m.stats[index(&m, ht(mcs, false))].prob, ONE, "MCS {mcs}"); }
        assert_eq!(m.probability(index(&m, ht(3, false))), None, "inherited, not measured");
    }

    #[test]
    fn the_table_is_three_throughputs_and_the_best_probability_and_a_sample_leads_with_one_try() {
        let mut m = minstrel();
        let mut t = 0;
        while t < 1_000_000 { send(&mut m, t, 8, &|p| p != ht(7, true)); t += 1_000; }
        assert_eq!(m.table.iter().map(|s| s.rate).collect::<Vec<_>>(), vec![m.max_tp[0], m.max_tp[1], m.max_tp[2], m.max_prob]);
        assert_eq!(m.rates[m.max_tp[0]], ht(7, false));
        // the sample time has come again: a sample first, the table's entries 1-3 behind it
        let c = m.chain(t + SAMPLE_US);
        if m.sampling {
            assert_eq!(c[0].tries, 1);
            assert_eq!(&c[1..], &m.table[1..]);
        }
        let c = m.chain(t + SAMPLE_US + 1);
        assert!(!m.sampling && c == m.table, "then not again before 20 ms");
    }

    #[test]
    fn sudden_death_of_the_short_gi_group_falls_to_the_long_gi_groups_best() {
        let mut m = minstrel();
        let mut t = 0;
        while t < 1_000_000 { send(&mut m, t, 8, &|_| true); t += 1_000; }
        assert_eq!(m.rates[m.max_tp[0]], ht(7, true));
        // unanswered A-MPDUs of 8 at the top rate within the interval, until under a quarter of
        // its attempts succeeded
        let top = m.max_tp[0];
        let t = m.last_update_us + 1;
        while m.stats[top].success >= m.stats[top].attempts / 4 { assert_eq!(m.max_tp[0], top); m.tx_status(&[Stage { rate: top, tries: 1 }], 0, 8, t); }
        assert_eq!(m.rates[m.max_tp[0]], ht(7, false), "the long-GI group's best, not a slower rate");
        // and from the long-GI group there is no lower group of one stream: it stays
        let top = m.max_tp[0];
        for _ in 0..8 { m.tx_status(&[Stage { rate: top, tries: 1 }], 0, 8, t); }
        assert_eq!(m.rates[m.max_tp[0]], ht(7, false));
    }

    #[test]
    fn sampling_never_goes_below_the_tables_slowest_rate() {
        let mut m = minstrel();
        let mut t = 0;
        while t < 1_000_000 { send(&mut m, t, 8, &|_| true); t += 1_000; }
        let slowest = m.table.iter().map(|s| m.duration_ns[s.rate]).max().unwrap();
        for _ in 0..200 {
            t += SAMPLE_US;
            let c = m.chain(t);
            if m.sampling { assert!(m.duration_ns[c[0].rate] < slowest, "{:?}", m.rates[c[0].rate]); }
        }
    }

    #[test]
    fn after_a_sudden_move_the_statistics_walk_the_table_down_to_what_works() {
        let mut m = minstrel();
        let mut t = 0;
        while t < 1_000_000 { send(&mut m, t, 8, &|_| true); t += 1_000; }
        // from here only MCS 0 and 1 and CCK get through: every 5 ms one frame
        let works = |p: Phy| matches!(p, Phy::Ht { mcs: 0..=1, .. } | Phy::Dsss { .. });
        let start = t;
        let mut first_ok = None;
        while t < start + 2_000_000 {
            let r = send(&mut m, t, 1, &works);
            if std::env::var("MINSTREL_TRACE").is_ok() { eprintln!("{} {:?} {:?} {:?}", t - start, r, m.table.iter().map(|s| (m.rates[s.rate], s.tries)).collect::<Vec<_>>(), m.sampling); }
            if r.is_some() && first_ok.is_none() { first_ok = Some(t - start); }
            t += 5_000;
        }
        let first_ok = first_ok.expect("a frame got through");
        // the table walks down a rate or two per update with attempts: MCS 1 after about 400 ms
        assert!(first_ok <= 600_000, "{first_ok} us");
        assert!(works(m.rates[m.max_tp[0]]), "settled on {:?}", m.rates[m.max_tp[0]]);
    }

    #[test]
    fn tries_fit_the_segment_and_are_two_under_20_percent() {
        let mut m = minstrel();
        let mut t = 0;
        while t < 1_000_000 { send(&mut m, t, 8, &|_| true); t += 1_000; }
        let i = m.max_tp[0];
        m.calc_retransmit(i);
        let s = m.stats[i];
        assert!(s.retry_count > 2 && s.retry_count <= 10 && s.retry_count_rts <= s.retry_count, "{s:?}");
        m.stats[i].prob = frac(15, 100);
        assert_eq!(m.set_rate(0, i).tries, 2);
    }

    #[test]
    fn the_stepper_leaves_a_sudden_fall_within_a_few_ppdus() {
        // the vendor profiles' firmware sees every PPDU: two failed in a row step one rate down
        let mut s = Stepper::new(rate_set(StaCaps::HT), 2, 0.30, 0.10, 100_000, 3, 7, 0);
        let works = |p: Phy| matches!(p, Phy::Ht { mcs: 0..=1, .. } | Phy::Dsss { .. });
        let mut ppdus = 0;
        while !works(s.rates[s.current]) {
            let chain = s.chain();
            let used: Vec<Stage> = chain.iter().map(|st| Stage { rate: st.rate, tries: st.tries }).collect();
            s.tx_status(&used, 0, 1, ppdus * 1_000);
            ppdus += 1;
        }
        assert_eq!(s.rates[s.current], Phy::Ht { mcs: 1, sgi: false, bw40: false });
        assert!(ppdus <= 12, "{ppdus} PPDUs");
    }

    #[test]
    fn the_stepper_counts_its_error_rate_over_windows_not_since_the_rate_last_changed() {
        // a second at the top rate without a loss, then every aggregate loses half its MPDUs:
        // above `per_down` within a window, so the stepper leaves the top rate (counted since the
        // rate last changed, the clean second kept the error rate under 30 % for over a second)
        let mut s = Stepper::new(rate_set(StaCaps::HT), 2, 0.30, 0.10, 100_000, 4, 4, 0);
        let top = s.current;
        let mut t = 0;
        while t < 1_000_000 { s.tx_status(&[Stage { rate: top, tries: 1 }], 4, 4, t); t += 1_000; }
        assert_eq!(s.current, top);
        let start = t;
        while s.current == top && t < start + 1_000_000 { s.tx_status(&[Stage { rate: top, tries: 1 }], 2, 4, t); t += 1_000; }
        assert_eq!(s.current, top - 1);
        assert!(t - start <= 110_000, "stepped down {} µs into the losses", t - start);
    }

    #[test]
    fn mediateks_table_falls_per_mpdu_through_mcs0_to_single_legacy_frames() {
        // an ESP32 in 2.4 GHz: the chosen rate for 3 transmissions (a guess), MCS 0 with the short
        // GI for 3, OFDM 6 Mbit/s for 2, CCK 1 Mbit/s for the rest of the 15
        let a = Agbs::new(mediatek_rate_set(ESP32), 0.30, 0.10, 500_000, 100_000, 0);
        assert_eq!(a.rates[a.current], ht(7, true), "it starts at the top");
        let by_try: Vec<Phy> = (0..15).map(|k| a.rates[a.entry(k)]).collect();
        let mut want = vec![ht(7, true); 3];
        want.extend([ht(0, true); 3]);
        want.extend([Phy::Ofdm { mbps: 6 }; 2]);
        want.extend([Phy::Dsss { rate_100kbps: 10, short_preamble: false }; 7]);
        assert_eq!(by_try, want);
        // no entry is faster than the chosen rate, and 5 GHz ends at OFDM 6
        let mut low = Agbs::new(mediatek_rate_set(ESP32), 0.30, 0.10, 500_000, 100_000, 0);
        low.current = 1;
        assert!((0..15).all(|k| low.entry(k) <= 1));
        let a5 = Agbs::new(mediatek_rate_set(StaCaps { band5: true, ..ESP32 }), 0.30, 0.10, 500_000, 100_000, 0);
        assert_eq!(a5.rates[a5.entry(14)], Phy::Ofdm { mbps: 6 });
        // the rates are those the capture saw: no CCK 2-11, no OFDM above 6 for an HT station
        assert_eq!(mediatek_rate_set(ESP32).len(), 10);
    }

    #[test]
    fn mediateks_firmware_starts_where_a_frame_was_delivered_and_climbs_per_quick_interval() {
        let mut a = Agbs::new(mediatek_rate_set(ESP32), 0.30, 0.10, 500_000, 100_000, 0);
        let top = a.current;
        // a frame delivered at its 1 Mbit/s entry: the next frames start there at once
        a.tx_status(0, 1, 1, 1_000_000);
        assert_eq!(a.current, 0);
        // then one rate up per quick interval (100 ms) while under 10 % fail
        let mut t = 1_000_000;
        let mut ups = Vec::new();
        while a.current < top {
            t += 1_000;
            let before = a.current;
            a.tx_status(a.entry(0), 1, 1, t);
            if a.current != before { ups.push(t - 1_000_000); }
        }
        assert_eq!(ups.len(), top);
        assert!(ups.windows(2).all(|w| (100_000..=101_000).contains(&(w[1] - w[0]))), "{ups:?}");
        // at the top it is judged every 500 ms: a burst of losses after the quick interval steps
        // down only once 500 ms have passed since the last judgement
        let at_top = t;
        let mut t = at_top + 101_000;
        a.tx_status(a.entry(0), 4, 4, t); // the quick judgement: nothing to climb to
        while a.current == top { t += 1_000; a.tx_status(a.entry(0), 4, 0, t); }
        assert!(t - (at_top + 101_000) >= 500_000, "{} µs", t - at_top);
        assert_eq!(a.current, top - 1);
    }

    #[test]
    fn the_steppers_series_takes_the_profiles_number_of_rates() {
        let mut s = Stepper::new(rate_set(StaCaps::HT), 2, 0.30, 0.10, 100_000, 4, 4, 0);
        let top = s.current;
        assert_eq!(s.chain(), (0..4).map(|k| Stage { rate: top - k, tries: 4 }).collect::<Vec<_>>());
    }

    #[test]
    fn the_stepper_steps_down_on_failures_and_probes_up_later() {
        let mut s = Stepper::new(rate_set(StaCaps::HT), 2, 0.30, 0.10, 100_000, 3, 7, 0);
        let top = s.current;
        s.tx_status(&[Stage { rate: top, tries: 4 }], 0, 1, 1_000);
        assert_eq!(s.current, top);
        s.tx_status(&[Stage { rate: top, tries: 4 }], 0, 1, 2_000);
        assert_eq!(s.current, top - 1, "two failed PPDUs in a row");
        s.tx_status(&[Stage { rate: top - 1, tries: 1 }], 4, 4, 50_000);
        assert_eq!(s.current, top - 1);
        s.tx_status(&[Stage { rate: top - 1, tries: 1 }], 4, 4, 102_000);
        assert_eq!(s.current, top, "100 ms clean: one up");
    }
}
