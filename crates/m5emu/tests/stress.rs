//! Many runs at once must all end the way a run ends: with an exit code, never killed by a
//! signal. A SIGSEGV or SIGBUS in m5emu is a bug in its unsafe code (the JIT's code memory and
//! the host pointers its TLB hands to generated code, the raw copies of the DMA models, the
//! descriptors `--branches` moves around a `fork`), and such bugs tend to show only now and then:
//! with another seed, another layout of the host's memory, or the host busy enough to reorder
//! what the kernel does. This test runs the given images over and over, more at a time than the
//! host has cores, each with its own seed, as `--branches` when asked, and fails on the first
//! run a signal ended, naming the command line that repeats it.
//!
//! Needs the mask ROMs and firmware images, so it is ignored by default:
//!
//!     M5EMU_ROM=$PWD/rom M5EMU_STRESS='esp32-s3-lcd-ev-board-v1.4:ev2.bin;esp32-s3-lcd-ev-board-v1.4:ev1p4.bin' \
//!         M5EMU_STRESS_RUNS=64 M5EMU_STRESS_JOBS=16 \
//!         cargo test --profile fast -p m5emu --test stress -- --ignored --nocapture
//!
//! A case is `device:image`, with `#seconds` for its emulated time (default
//! `M5EMU_STRESS_SECONDS`, 15). `M5EMU_STRESS_BRANCHES=1` runs every other run as two branches
//! of one boot. A firmware that restarts over and over (xiaozhi's LCD EV Board 2 build on the
//! v1.4 sub-board: 150 restarts and several flushes of the JIT's code cache in 15 s) is the kind
//! of load the case list should include. `M5EMU_JIT_FLUSH_EVERY=200` (inherited by the runs)
//! writes the JIT's code cache over and over, which shows stale-code bugs within seconds.
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

fn env(name: &str) -> Option<String> { std::env::var(name).ok().filter(|v| !v.is_empty()) }

#[test]
#[ignore]
fn no_run_ends_by_a_signal() {
    let Some(spec) = env("M5EMU_STRESS") else { eprintln!("M5EMU_STRESS is not set: nothing to run"); return };
    let cases: Vec<(String, String, f64)> = spec.split(';').filter(|s| !s.is_empty()).map(|c| {
        let (c, seconds) = match c.rsplit_once('#') { Some((c, t)) => (c, t.parse().expect("#seconds")), None => (c, env("M5EMU_STRESS_SECONDS").map_or(15.0, |s| s.parse().expect("M5EMU_STRESS_SECONDS"))) };
        let (device, image) = c.split_once(':').unwrap_or_else(|| panic!("{c}: expected device:image"));
        (device.to_string(), image.to_string(), seconds)
    }).collect();
    let runs: usize = env("M5EMU_STRESS_RUNS").map_or(32, |s| s.parse().expect("M5EMU_STRESS_RUNS"));
    let jobs: usize = env("M5EMU_STRESS_JOBS").map_or_else(|| std::thread::available_parallelism().map_or(4, |n| n.get() * 2), |s| s.parse().expect("M5EMU_STRESS_JOBS"));
    let branches = env("M5EMU_STRESS_BRANCHES").is_some();
    let next = AtomicUsize::new(0);
    let failures = Mutex::new(Vec::new());
    std::thread::scope(|s| {
        for _ in 0..jobs.max(1) {
            s.spawn(|| loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                if i >= runs { break; }
                let (device, image, seconds) = &cases[i % cases.len()];
                let seed = (i as u64 + 1).to_string();
                let mut cmd = Command::new(env!("CARGO_BIN_EXE_m5emu"));
                cmd.args(["--device", device, "--no-web", "--fast", "--seed", &seed, "--epoch", "1767225600", "--no-internet"]);
                if branches && i % 2 == 1 {
                    // two branches leaving the trunk halfway, as regress.py runs proofs of one image
                    let dir = std::env::temp_dir().join(format!("m5emu-stress-{}-{i}", std::process::id()));
                    std::fs::create_dir_all(&dir).expect("temporary directory");
                    let line = |n: &str| format!("{{\"name\":\"{n}\",\"at\":{},\"seconds\":{seconds},\"stdout\":\"{}\",\"stderr\":\"{}\"}}\n",
                        seconds / 2.0, dir.join(format!("{n}.out")).display(), dir.join(format!("{n}.err")).display());
                    let file = dir.join("branches.jsonl");
                    std::fs::write(&file, line("a") + &line("b")).expect("branch file");
                    cmd.args(["--branch-jobs", "2", "--branches"]).arg(&file);
                } else {
                    cmd.args(["--seconds", &seconds.to_string()]);
                }
                cmd.arg(image);
                let out = cmd.output().unwrap_or_else(|e| panic!("m5emu: {e}"));
                #[cfg(unix)]
                {
                    use std::os::unix::process::ExitStatusExt;
                    if let Some(sig) = out.status.signal() {
                        let tail = String::from_utf8_lossy(&out.stderr).lines().rev().take(8).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join("\n");
                        failures.lock().unwrap().push(format!("signal {sig}: {cmd:?}\n{tail}"));
                    }
                }
                eprintln!("[stress] run {i}: {device} seed {seed}: {}", out.status);
            });
        }
    });
    let failures = failures.into_inner().unwrap();
    assert!(failures.is_empty(), "{} of {runs} runs ended by a signal:\n{}", failures.len(), failures.join("\n\n"));
}
