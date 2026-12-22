// Random register traffic into a SoC's peripherals: writes of random and boundary values to
// random registers of the peripheral windows, reads (which pop FIFOs and clear W1C bits), and
// time passing between them. The property is the robustness rule of the project: whatever a
// firmware writes to a register, the models neither panic (a division by a zero divider, an
// index or a shift from a register field, an overflow in a checked build) nor hang.
//
// Included by each SoC crate's `tests/register_fuzz.rs` with its bus and windows. The number
// of operations is `M5EMU_REGFUZZ_OPS` (default 20,000 per seed) over `M5EMU_REGFUZZ_SEEDS`
// seeds (default 4) from `M5EMU_REGFUZZ_FIRST`: a long campaign sets them high.

/// SplitMix64 (the world's generator, here without the dependency).
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: u64) -> u64 { self.next() % n.max(1) }
}

fn env_or(name: &str, default: u64) -> u64 { std::env::var(name).ok().and_then(|v| v.parse().ok()).unwrap_or(default) }

/// A value a firmware might write: anything, all ones, zero, one bit, a small number.
fn value(r: &mut Rng) -> u32 {
    match r.below(6) {
        0 => 0xffff_ffff,
        1 => 0,
        2 => 1 << r.below(32),
        3 => r.below(16) as u32,
        _ => r.next() as u32,
    }
}

/// An address in one of `windows` (start, end): a 4 KiB block, then mostly its first 256 bytes,
/// where the registers are.
fn address(r: &mut Rng, windows: &[(u32, u32)]) -> u32 {
    let (lo, hi) = windows[r.below(windows.len() as u64) as usize];
    let block = lo + 0x1000 * r.below(((hi - lo) / 0x1000) as u64) as u32;
    let off = if r.below(4) > 0 { r.below(0x40) as u32 * 4 } else { r.below(0x400) as u32 * 4 };
    block + off
}

fn register_fuzz<B: emu_core::Bus>(make: impl Fn() -> B, windows: &[(u32, u32)]) {
    let ops = env_or("M5EMU_REGFUZZ_OPS", 20_000);
    let first = env_or("M5EMU_REGFUZZ_FIRST", 0);
    for seed in first..first + env_or("M5EMU_REGFUZZ_SEEDS", 4) {
        let mut bus = make();
        let mut r = Rng(seed);
        for i in 0..ops {
            let a = address(&mut r, windows);
            let t = std::time::Instant::now();
            let what = match r.below(10) {
                0..=5 => { let v = value(&mut r); let _ = bus.write32(a, v); format!("write32 {a:#010x} {v:#x}") }
                6 => { let v = value(&mut r) as u8; let a = a + r.below(4) as u32; let _ = bus.write8(a, v); format!("write8 {a:#010x} {v:#x}") }
                7 | 8 => { let _ = bus.read32(a); format!("read32 {a:#010x}") }
                _ => { let c = 1 + r.below(50_000) as u32; bus.tick(c); format!("tick {c}") }
            };
            // one register access, or 50,000 cycles of time, that takes seconds is a hang in the
            // making (a timer the firmware set to fire every cycle costs some µs a cycle: slow,
            // as on silicon it is busy, but linear)
            assert!(t.elapsed().as_secs() < 2, "seed {seed} op {i}: {what} took {} ms", t.elapsed().as_millis());
        }
    }
}

/// Lazy device time (`esp_soc::devtime`): a bus that hands its devices the time only when one
/// could act, and one that does at every round (`M5EMU_EAGER_DEVICES`), driven by the same random
/// register traffic, answer the same in every register afterwards. It holds while every device's
/// time is additive and no deadline is late, which no device says of itself.
#[allow(dead_code)]
fn lazy_time_is_eager_time<B: emu_core::Bus>(make: impl Fn() -> B, windows: &[(u32, u32)]) {
    const ROUND: u32 = 64;
    let first = env_or("M5EMU_REGFUZZ_FIRST", 0);
    let mut wrong = Vec::new();
    for seed in first..first + env_or("M5EMU_REGFUZZ_LAZY_SEEDS", 24) {
        let mut lazy = make();
        std::env::set_var("M5EMU_EAGER_DEVICES", "1");
        let mut eager = make();
        std::env::remove_var("M5EMU_EAGER_DEVICES");
        let mut r = Rng(seed ^ 0x1a2);
        // a few blocks a seed, so that their registers are set up together
        let blocks: Vec<u32> = (0..3).map(|_| address(&mut r, windows) & !0xfff).collect();
        let mut log = Vec::new();
        for _ in 0..80 {
            let a = blocks[r.below(3) as usize] + r.below(0x40) as u32 * 4;
            if r.below(4) > 0 {
                let v = value(&mut r);
                log.push(format!("write {a:#010x} {v:#x}"));
                let _ = (lazy.write32(a, v), eager.write32(a, v));
            } else {
                let (x, y) = (lazy.read32(a), eager.read32(a));
                log.push(format!("read {a:#010x}"));
                if x.as_ref().ok() != y.as_ref().ok() { wrong.push(format!("seed {seed}: {a:#010x} reads {x:x?} lazily, {y:x?} eagerly, after {}", log.join(", "))); break; }
            }
            let rounds = [1, 7, 300, 4000][r.below(4) as usize];
            for _ in 0..rounds { lazy.tick(ROUND); eager.tick(ROUND); }
            log.push(format!("{rounds} rounds"));
        }
        if wrong.last().is_some_and(|w| w.starts_with(&format!("seed {seed}:"))) { continue; }
        'all: for &b in &blocks {
            for a in (b..b + 0x1000).step_by(4) {
                let (x, y) = (lazy.read32(a), eager.read32(a));
                if x.as_ref().ok() != y.as_ref().ok() { wrong.push(format!("seed {seed}: {a:#010x} reads {x:x?} lazily, {y:x?} eagerly, after {}", log.join(", "))); break 'all; }
            }
        }
    }
    assert!(wrong.is_empty(), "{} seeds:\n{}", wrong.len(), wrong.iter().map(|w| w.chars().take(900).collect::<String>()).collect::<Vec<_>>().join("\n"));
}
