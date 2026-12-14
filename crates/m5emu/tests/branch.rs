//! Branches must not change what firmware does: a run forked from a paused trunk
//! (`--branches`) prints, draws and ends exactly as the uninterrupted run with the same script —
//! the same console bytes, the same air trace and emulator log, the same registers of every
//! core at the end (`--dump-regs`) and the same screenshot, byte for byte. Each image is run
//! once on its own and once as branches leaving the trunk at a quarter, a half and three
//! quarters of the time before its first input (or its end) and at the default point (1 ms
//! before it), so
//! that the later branches also show that pausing the trunk did not disturb it.
//!
//! Needs the mask ROMs and firmware images, so it is ignored by default:
//!
//!     M5EMU_ROM=$PWD/rom M5EMU_BRANCH='core2-v1.0:fw.bin;dial:dial.bin@knob.txt#12;esp32-p4-wifi6-touch-lcd-4b:p4.bin+c6.bin' \
//!         cargo test --profile fast -p m5emu --test branch -- --ignored --nocapture
//!
//! A case is `device:image`, with `+coprocessor-image` for a board's co-processor, `@script`
//! for an input script and `#seconds` for its emulated time (default `M5EMU_BRANCH_SECONDS`, 6).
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

fn common(case: &Case) -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_m5emu"));
    c.args(["--device", &case.device, "--no-web", "--fast", "--seed", "1", "--epoch", "1767225600", "--no-internet", "--dump-regs", "--debug", "air"]);
    if let Some(co) = &case.coprocessor { c.args(["--coprocessor", co]); }
    c
}

fn read(path: &Path) -> Vec<u8> { std::fs::read(path).unwrap_or_else(|e| panic!("{}: {e}", path.display())) }

/// Run one case both ways; the differences found, as messages.
fn branch_case(case: &Case, seconds: f64, dir: &Path) -> Vec<String> {
    std::fs::create_dir_all(dir).unwrap();
    let mut plain = common(case);
    plain.args(["--seconds", &seconds.to_string(), "--screenshot"]).arg(dir.join("plain.png"));
    if let Some(s) = &case.script { plain.args(["--script", s]); }
    let out = plain.arg(&case.image).output().unwrap();
    assert!(out.status.success(), "{}: the uninterrupted run failed:\n{}", case.device, String::from_utf8_lossy(&out.stderr));
    std::fs::write(dir.join("plain.out"), &out.stdout).unwrap();
    std::fs::write(dir.join("plain.err"), &out.stderr).unwrap();

    // a branch leaves the trunk before its first input
    let first = case.script.as_ref().map_or(seconds, |s| std::fs::read_to_string(s).unwrap().lines()
        .filter_map(|l| l.split_whitespace().next()?.parse::<f64>().ok()).fold(seconds, f64::min));
    let points = [Some(first / 4.0), Some(first / 2.0), Some(first * 0.75), None];
    let mut lines = String::new();
    for (i, at) in points.iter().enumerate() {
        let path = |ext: &str| dir.join(format!("b{i}.{ext}")).display().to_string();
        let at = at.map_or(String::new(), |a| format!(",\"at\":{a}"));
        let script = case.script.as_ref().map_or(String::new(), |s| format!(",\"script\":\"{s}\""));
        lines += &format!("{{\"name\":\"b{i}\",\"seconds\":{seconds}{at}{script},\"screenshot\":\"{}\",\"stdout\":\"{}\",\"stderr\":\"{}\"}}\n",
                          path("png"), path("out"), path("err"));
    }
    std::fs::write(dir.join("branches"), lines).unwrap();
    let out = common(case).arg("--branches").arg(dir.join("branches")).args(["--branch-jobs", "2"]).arg(&case.image).output().unwrap();
    assert!(out.status.success(), "{}: the branched run failed:\n{}", case.device, String::from_utf8_lossy(&out.stderr));

    let mut diffs = Vec::new();
    for i in 0..points.len() {
        for ext in ["out", "err", "png"] {
            let (a, b) = (read(&dir.join(format!("plain.{ext}"))), read(&dir.join(format!("b{i}.{ext}"))));
            if a != b {
                let at = a.iter().zip(&b).position(|(x, y)| x != y).unwrap_or(a.len().min(b.len()));
                diffs.push(format!("{}: branch {i} ({:?} s): {ext} differs from byte {at} ({} and {} bytes)", case.device, points[i], a.len(), b.len()));
            }
        }
    }
    diffs
}

#[test]
#[ignore = "needs the mask ROMs and firmware images: M5EMU_ROM and M5EMU_BRANCH"]
fn a_branch_repeats_the_uninterrupted_run() {
    let Some(cases) = env("M5EMU_BRANCH") else { panic!("set M5EMU_BRANCH (see the top of tests/branch.rs)") };
    let seconds: f64 = env("M5EMU_BRANCH_SECONDS").map_or(6.0, |s| s.parse().expect("M5EMU_BRANCH_SECONDS"));
    let root: PathBuf = std::env::temp_dir().join(format!("m5emu-branch-{}", std::process::id()));
    let mut diffs = Vec::new();
    for (n, spec) in cases.split(';').filter(|s| !s.is_empty()).enumerate() {
        let case = parse(spec);
        let found = branch_case(&case, case.seconds.unwrap_or(seconds), &root.join(format!("{n}-{}", case.device)));
        eprintln!("{}: {}", case.device, if found.is_empty() { "identical" } else { "DIFFERENT" });
        diffs.extend(found);
    }
    if diffs.is_empty() { let _ = std::fs::remove_dir_all(&root); }
    assert!(diffs.is_empty(), "branches differ from the uninterrupted runs (files in {}):\n{}", root.display(), diffs.join("\n"));
}
