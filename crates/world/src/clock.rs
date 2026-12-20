//! What a run is a function of, besides the firmware and the scenario: the seed every random
//! draw comes from and the epoch emulated time starts at (docs/world/README.md, "Determinism").
//!
//! The world never reads the wall clock. Emulated time is the SoC's cycle count in µs; the
//! epoch says which Unix time µs 0 is. Random numbers come from SplitMix64 streams over
//! (seed, entity, purpose), so a new consumer does not shift the numbers an old one draws.

/// SplitMix64 (Steele, Lea, Flood: "Fast splittable pseudorandom number generators", OOPSLA
/// 2014; the constants are those of `java.util.SplittableRandom`).
#[derive(Clone, Debug, Default, PartialEq, Eq, emu_snap::Snap)]
pub struct SplitMix64 { state: u64 }

impl SplitMix64 {
    pub fn new(seed: u64) -> Self { SplitMix64 { state: seed } }
    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
    /// A uniform draw in [0, n), n > 0 (Lemire's multiply-shift; the bias is below 2^-32 for
    /// the small n the world uses).
    pub fn below(&mut self, n: u64) -> u64 { ((self.next_u64() as u128 * n as u128) >> 64) as u64 }
}

/// FNV-1a over a purpose name: stable across builds and platforms, unlike `std`'s hashers.
fn fnv1a(s: &str) -> u64 {
    s.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ b as u64).wrapping_mul(0x0100_0000_01b3))
}

/// The seed and the epoch of a run.
#[derive(Clone, Copy, Debug, PartialEq, Eq, emu_snap::Snap)]
pub struct Clock {
    pub seed: u64,
    /// Unix time in ms at emulated µs 0.
    pub epoch_ms: u64,
}

impl Clock {
    pub fn new(seed: u64, epoch_ms: u64) -> Self { Clock { seed, epoch_ms } }
    /// The random stream of `entity` for `purpose` ("soc-rng", "ap-backoff", ...).
    pub fn stream(&self, entity: u64, purpose: &str) -> SplitMix64 {
        let mut mix = SplitMix64::new(self.seed ^ fnv1a(purpose).rotate_left(17) ^ entity.wrapping_mul(0x9e37_79b9_7f4a_7c15));
        SplitMix64::new(mix.next_u64())
    }
    /// Unix time in ms at emulated `now_us`.
    pub fn unix_ms(&self, now_us: u64) -> u64 { self.epoch_ms + now_us / 1000 }
    /// Unix time as (seconds, nanoseconds) at emulated `now_us`.
    pub fn unix_time(&self, now_us: u64) -> (u64, u32) {
        let ns = self.epoch_ms as u128 * 1_000_000 + now_us as u128 * 1000;
        ((ns / 1_000_000_000) as u64, (ns % 1_000_000_000) as u32)
    }
}

impl Default for Clock {
    /// Seed 0 at 2025-12-08 13:20 UTC: what tests get when they do not care.
    fn default() -> Self { Clock { seed: 0, epoch_ms: 1_765_200_000_000 } }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splitmix64_matches_the_reference_sequence() {
        // the first outputs of SplitMix64 from seed 0 (reference implementation by Vigna)
        let mut r = SplitMix64::new(0);
        assert_eq!(r.next_u64(), 0xe220_a839_7b1d_cdaf);
        assert_eq!(r.next_u64(), 0x6e78_9e6a_a1b9_65f4);
    }

    #[test]
    fn streams_are_independent_of_each_other_and_repeatable() {
        let c = Clock::new(42, 0);
        let a: Vec<u64> = { let mut s = c.stream(0, "soc-rng"); (0..4).map(|_| s.next_u64()).collect() };
        let b: Vec<u64> = { let mut s = c.stream(0, "soc-rng"); (0..4).map(|_| s.next_u64()).collect() };
        assert_eq!(a, b);
        assert_ne!(c.stream(1, "soc-rng").next_u64(), a[0], "another entity");
        assert_ne!(c.stream(0, "ap-backoff").next_u64(), a[0], "another purpose");
        assert_ne!(Clock::new(43, 0).stream(0, "soc-rng").next_u64(), a[0], "another seed");
    }

    #[test]
    fn unix_time_follows_emulated_time_from_the_epoch() {
        let c = Clock::new(0, 1_000_000_000_123);
        assert_eq!(c.unix_time(0), (1_000_000_000, 123_000_000));
        assert_eq!(c.unix_time(1_000_001), (1_000_000_001, 123_001_000));
        assert_eq!(c.unix_ms(2_500), 1_000_000_000_125);
    }
}
