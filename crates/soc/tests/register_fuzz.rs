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

/// The writes that arm a comparator of the SYSTIMER at `base`, once or periodically, with its interrupt.
#[allow(dead_code)]
fn systimer_alarm(base: u32, r: &mut Rng) -> Vec<(u32, u32)> {
    let (t, ticks, periodic) = (r.below(3) as u32, 1 + r.below(400) as u32, r.below(2) as u32);
    // CONF (both units and every comparator on), UNIT0 to 0 through its LOAD, INT_CLR and INT_ENA,
    // the target and its CONF, COMPn_LOAD
    vec![(base, 0x6700_0000), (base + 0x0c, 0), (base + 0x10, 0), (base + 0x5c, 1), (base + 0x6c, 7), (base + 0x64, 7),
         (base + 0x1c + 8 * t, 0), (base + 0x20 + 8 * t, ticks), (base + 0x34 + 4 * t, periodic << 30 | ticks), (base + 0x50 + 4 * t, 1)]
}
/// The same for timer 0 of the ESP32's timer group at `base`.
#[allow(dead_code)]
fn timg_alarm(base: u32, r: &mut Rng) -> Vec<(u32, u32)> {
    // LOAD (0) and the alarm, INT_CLR and INT_ENA; CONFIG: EN, INCREASE, AUTORELOAD, DIVIDER, ALARM_EN
    vec![(base + 0x18, 0), (base + 0x1c, 0), (base + 0x20, 1), (base + 0x10, 1 + r.below(400) as u32), (base + 0x14, 0), (base + 0xa4, 0xf), (base + 0x98, 1),
         (base, 3 << 30 | (r.below(2) as u32) << 29 | (2 + r.below(4) as u32) << 13 | 1 << 10)]
}

/// No device acts before the deadline the bus names: the same two buses, looked at after every round
/// through `sources` (the interrupt sources, which reading does not deliver time for), so that an
/// interrupt that comes later lazily shows. `alarm` arms a timer (random writes hardly ever do, with
/// its interrupt on), which the traffic then disturbs or not. `event` is the bus's next device event, where it cuts
/// rounds (`SocBus::next_event`): it must not depend on when time was last delivered.
#[allow(dead_code)]
fn no_deadline_is_late<B: emu_core::Bus>(make: impl Fn() -> B, windows: &[(u32, u32)], alarm: impl Fn(&mut Rng) -> Vec<(u32, u32)>, sources: impl Fn(&B) -> [u32; 4], event: impl Fn(&B) -> Option<u64>) {
    let first = env_or("M5EMU_REGFUZZ_FIRST", 0);
    let mut wrong = Vec::new();
    'seeds: for seed in first..first + env_or("M5EMU_REGFUZZ_LAZY_SEEDS", 48) {
        let mut lazy = make();
        std::env::set_var("M5EMU_EAGER_DEVICES", "1");
        let mut eager = make();
        std::env::remove_var("M5EMU_EAGER_DEVICES");
        let mut r = Rng(seed ^ 0xdead);
        let blocks: Vec<u32> = (0..2).map(|_| address(&mut r, windows) & !0xfff).collect();
        let mut log = Vec::new();
        for _ in 0..60 {
            let mut writes = if r.below(2) == 0 { alarm(&mut r) } else { Vec::new() };
            for _ in 0..1 + r.below(8) { writes.push((blocks[r.below(2) as usize] + r.below(0x40) as u32 * 4, value(&mut r))); }
            for (a, v) in writes {
                log.push(format!("write {a:#010x} {v:#x}"));
                let _ = (lazy.write32(a, v), eager.write32(a, v));
            }
            for i in 0..[1, 20, 200, 1500][r.below(4) as usize] {
                let round = 1 + r.below(64) as u32;
                (lazy.tick(round), eager.tick(round));
                let (x, y, m, n) = (sources(&lazy), sources(&eager), event(&lazy), event(&eager));
                if x != y || m != n {
                    wrong.push(format!("seed {seed}: round {i}: sources {x:x?} lazily, {y:x?} eagerly, next event in {m:?} and {n:?}, after {}", log.iter().rev().take(24).rev().cloned().collect::<Vec<_>>().join(", ")));
                    continue 'seeds;
                }
            }
            log.push("rounds".into());
        }
    }
    assert!(wrong.is_empty(), "{} seeds:\n{}", wrong.len(), wrong.iter().map(|w| w.chars().take(1200).collect::<String>()).collect::<Vec<_>>().join("\n"));
}

/// Firmware sees a debugger on the cores in each core's CORE_n_DEBUG_MODE (DEBUG_MODULE_ACTIVE, bit 1),
/// and none without it.
#[allow(dead_code)]
fn debugger_is_seen<S: esp_soc::Soc>(mut bus: S::Bus) {
    use emu_core::Bus as _;
    assert_eq!(S::DEBUG_MODE_REGS.len(), S::CORES);
    for attached in [false, true] {
        esp_soc::SocBus::misc(&mut bus).debug_mode = if attached { S::DEBUG_MODE_REGS } else { &[] };
        for &at in S::DEBUG_MODE_REGS { assert_eq!(bus.read32(at).unwrap() >> 1 & 1 == 1, attached, "{at:#010x}"); }
    }
}
