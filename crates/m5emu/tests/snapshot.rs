//! A snapshot must not change what firmware does: a run that saves one (`--save-snapshot`) prints
//! and draws exactly as the uninterrupted run, and a run that loads it in a new process
//! (`--load-snapshot`) and goes on with the same script ends exactly as the uninterrupted run —
//! the console bytes after the snapshot's time, the air trace and the emulator log after it, the
//! registers of every core at the end (`--dump-regs`) and the screenshot, byte for byte. Each
//! image is saved at half the time before its first input (or its end), at 1 ms before it, and
//! at a random time of the run (seeded by `M5EMU_SNAPSHOT_SEED`, default 1), which may be after
//! inputs: the script is in the snapshot, so that load runs without `--script`. A loaded run must
//! print its log (the end-of-run lines at least): an empty one is a failure, not a match. Two
//! processes saving at the same time write the same file, byte for byte (no host address or
//! hash order in it).
//!
//! Needs the mask ROMs and firmware images, so it is ignored by default:
//!
//!     M5EMU_ROM=$PWD/rom M5EMU_SNAPSHOT='core2-v1.0:fw.bin;dial:dial.bin@knob.txt#12;esp32-p4-wifi6-touch-lcd-4b:p4.bin+c6.bin' \
//!         cargo test --profile fast -p m5emu --test snapshot -- --ignored --nocapture
//!
//! Cases are written as for tests/branch.rs: `device:image`, `+coprocessor-image`, `@script`,
//! `#seconds` (default `M5EMU_SNAPSHOT_SECONDS`, 6).
use std::path::{Path, PathBuf};
use std::process::Command;

fn env(name: &str) -> Option<String> { std::env::var(name).ok().filter(|v| !v.is_empty()) }

struct Case { device: String, image: String, coprocessor: Option<String>, script: Option<String>, seconds: Option<f64> }

fn parse(spec: &str) -> Case {
    let (spec, seconds) = match spec.rsplit_once('#') { Some((s, t)) => (s, Some(t.parse().expect("#seconds"))), None => (spec, None) };
    let (device, rest) = spec.split_once(':').unwrap_or_else(|| panic!("{spec}: expected device:image"));
    let (rest, script) = match rest.split_once('@') { Some((r, s)) => (r, Some(s.to_string())), None => (rest, None) };
    let (image, coprocessor) = match rest.split_once('+') { Some((i, c)) => (i, Some(c.to_string())), None => (rest, None) };
    Case { device: device.into(), image: image.into(), coprocessor, script, seconds }
}

/// A run of the case to `seconds`, with its script (unless a loaded snapshot holds it), a
/// screenshot (an empty file for a board without a display) and its output in `dir/name.*`.
fn run(case: &Case, seconds: f64, dir: &Path, name: &str, extra: &[String], script: bool) -> (Vec<u8>, Vec<u8>) {
    let command = |screen: bool| {
        let mut c = Command::new(env!("CARGO_BIN_EXE_m5emu"));
        c.args(["--device", &case.device, "--no-web", "--fast", "--seed", "1", "--epoch", "1767225600", "--no-internet", "--dump-regs", "--debug", "air"]);
        if let Some(co) = &case.coprocessor { c.args(["--coprocessor", co]); }
        if let (Some(s), true) = (&case.script, script) { c.args(["--script", s]); }
        c.args(["--seconds", &seconds.to_string()]);
        if screen { c.arg("--screenshot").arg(dir.join(format!("{name}.png"))); }
        c.args(extra).arg(&case.image).output().unwrap()
    };
    let mut out = command(true);
    if !out.status.success() && String::from_utf8_lossy(&out.stderr).contains("has no display") {
        out = command(false);
        std::fs::write(dir.join(format!("{name}.png")), b"").unwrap();
    }
    std::fs::write(dir.join(format!("{name}.out")), &out.stdout).unwrap();
    std::fs::write(dir.join(format!("{name}.err")), &out.stderr).unwrap();
    assert!(out.status.success(), "{}: run {name} failed:\n{}", case.device, String::from_utf8_lossy(&out.stderr));
    (out.stdout, out.stderr)
}

/// The emulator's log without what depends on compiled code (how many blocks the JIT built).
fn log(err: &[u8]) -> String { String::from_utf8_lossy(err).lines().filter(|l| !l.starts_with("[emu] jit:")).map(|l| format!("{l}\n")).collect() }

/// A time in (0.05, seconds - 0.05) from a seed and the case (SplitMix64), to the millisecond.
fn random_time(seed: u64, case: &Case, seconds: f64) -> f64 {
    let mut z = case.device.bytes().chain(case.image.bytes()).fold(seed, |h, b| (h ^ b as u64).wrapping_mul(0x0000_0100_0000_01b3));
    z = z.wrapping_add(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^= z >> 31;
    let span = (seconds - 0.1).max(0.0);
    ((0.05 + span * (z >> 11) as f64 / (1u64 << 53) as f64) * 1000.0).round() / 1000.0
}

/// Save and load one case at three points; the differences found, as messages.
fn snapshot_case(case: &Case, seconds: f64, seed: u64, dir: &Path) -> Vec<String> {
    std::fs::create_dir_all(dir).unwrap();
    let (out, err) = run(case, seconds, dir, "plain", &[], true);
    let (png, err) = (std::fs::read(dir.join("plain.png")).unwrap(), log(&err));
    let first = case.script.as_ref().map_or(seconds, |s| std::fs::read_to_string(s).unwrap().lines()
        .filter_map(|l| l.split_whitespace().next()?.parse::<f64>().ok()).fold(seconds, f64::min));
    let mut diffs = Vec::new();
    let differ = |diffs: &mut Vec<String>, what: String, a: &[u8], b: &[u8]| if a != b {
        let at = a.iter().zip(b).position(|(x, y)| x != y).unwrap_or(a.len().min(b.len()));
        diffs.push(format!("{}: {what} differs from byte {at} ({} and {} bytes)", case.device, a.len(), b.len()));
    };
    let late = random_time(seed, case, seconds);
    for (i, at) in [first / 2.0, first - 0.001, late].into_iter().enumerate() {
        let file = dir.join(format!("s{i}.snap")).display().to_string();
        // saving: the run goes on unchanged, and says how much of its console came before the snapshot
        let (save_out, save_err) = run(case, seconds, dir, &format!("save{i}"), &["--save-snapshot".into(), format!("{at}:{file}")], true);
        let before: Option<usize> = String::from_utf8_lossy(&save_err).lines().find_map(|l| l.strip_prefix("[emu] snapshot at")?.rsplit_once("after ")?.1.split(' ').next()?.parse().ok());
        differ(&mut diffs, format!("the console of the run saving at {at} s"), &out, &save_out);
        differ(&mut diffs, format!("the screen of the run saving at {at} s"), &png, &std::fs::read(dir.join(format!("save{i}.png"))).unwrap());
        if i == 0 {
            // the file is the machine's state only: another process saving there writes the same bytes
            let again = dir.join("s0-again.snap").display().to_string();
            run(case, at, dir, "save0-again", &["--save-snapshot".into(), format!("{at}:{again}")], true);
            differ(&mut diffs, format!("the snapshot file saved again at {at} s"), &std::fs::read(&file).unwrap(), &std::fs::read(&again).unwrap());
        }
        // loading: the rest of the uninterrupted run; the script of a time after its first action
        // is the one in the snapshot
        let (load_out, load_err) = run(case, seconds, dir, &format!("load{i}"), &["--load-snapshot".into(), file], at < first);
        let load_err = log(&load_err);
        // the console after the snapshot, exactly: an empty one passes only where the uninterrupted run printed nothing after it
        match before {
            Some(n) if out.get(n..) == Some(&load_out[..]) => {}
            Some(n) => diffs.push(format!("{}: the console after loading at {at} s ({} bytes) is not the uninterrupted run's after its first {n} bytes ({} bytes)", case.device, load_out.len(), out.len().saturating_sub(n))),
            None => diffs.push(format!("{}: the run saving at {at} s did not say how much console came before the snapshot", case.device)),
        }
        // the log after the line saying where the loaded machine starts, which must reach the end of the run
        match load_err.split_once("the machine as it was at").and_then(|(_, t)| t.split_once('\n')).map(|(_, t)| t) {
            Some(tail) if tail.contains(" s emulated, ") && err.ends_with(tail) => {}
            Some(_) => diffs.push(format!("{}: the log after loading at {at} s is not the end of the uninterrupted run's", case.device)),
            None => diffs.push(format!("{}: the run loading at {at} s does not say where it starts", case.device)),
        }
        differ(&mut diffs, format!("the screen after loading at {at} s"), &png, &std::fs::read(dir.join(format!("load{i}.png"))).unwrap());
    }
    diffs
}

#[test]
#[ignore = "needs the mask ROMs and firmware images: M5EMU_ROM and M5EMU_SNAPSHOT"]
fn a_loaded_snapshot_repeats_the_uninterrupted_run() {
    let Some(cases) = env("M5EMU_SNAPSHOT") else { panic!("set M5EMU_SNAPSHOT (see the top of tests/snapshot.rs)") };
    let seconds: f64 = env("M5EMU_SNAPSHOT_SECONDS").map_or(6.0, |s| s.parse().expect("M5EMU_SNAPSHOT_SECONDS"));
    let seed: u64 = env("M5EMU_SNAPSHOT_SEED").map_or(1, |s| s.parse().expect("M5EMU_SNAPSHOT_SEED"));
    let root: PathBuf = std::env::temp_dir().join(format!("m5emu-snapshot-{}", std::process::id()));
    let mut diffs = Vec::new();
    for (n, spec) in cases.split(';').filter(|s| !s.is_empty()).enumerate() {
        let case = parse(spec);
        let found = snapshot_case(&case, case.seconds.unwrap_or(seconds), seed, &root.join(format!("{n}-{}", case.device)));
        eprintln!("{}: {}", case.device, if found.is_empty() { "identical" } else { "DIFFERENT" });
        diffs.extend(found);
    }
    if diffs.is_empty() { let _ = std::fs::remove_dir_all(&root); }
    assert!(diffs.is_empty(), "loaded snapshots differ from the uninterrupted runs (files in {}):\n{}", root.display(), diffs.join("\n"));
}
