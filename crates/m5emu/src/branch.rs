//! Branches (`--branches FILE`): boot once, then fork the process for every scenario. The
//! machine runs as one trunk without a script; at each branch's point it pauses, and a child
//! process — a copy-on-write copy of the whole machine: cores, memories, compiled code,
//! peripherals, chips, board and world — loads the branch's script and finishes the run as an
//! uninterrupted run with that script would (docs/snapshots.md).
//!
//! FILE (or `-` for stdin) holds one branch per line, a JSON object:
//!
//!     {"name":"menu","seconds":12,"script":"menu.txt","screenshot":"menu.png","stdout":"menu.out","stderr":"menu.err"}
//!
//! `seconds` is the branch's end and `stdout` / `stderr` the files its output goes to, starting
//! with everything the trunk printed before the branch point, so that each holds what an
//! uninterrupted run would print. `script`, `screenshot`, `coverage`, `name` and `at` are optional. `at` is
//! where the branch leaves the trunk, in emulated seconds; by default 1 ms before the script's
//! first action, or before the end. Lines are read one at a time, so the trunk only ever runs
//! forward: a branch whose point is behind the trunk is refused when an action of its script
//! or its end is behind it too. Several lines may share a point.
//!
//! A pause ends the run at the first scheduling round boundary at or after the point, without
//! shortening a round (`Machine::pause_at`): the trunk's schedule up to there is the
//! uninterrupted run's, which shortens a round only at a scripted action or at its end. The
//! margin of 1 ms keeps both after the boundary.
use crate::chip::Chip;
use esp_soc::{Machine, SocBus as _};
use std::fs::File;
use std::io::{BufRead, Write};
use std::os::fd::{AsRawFd, FromRawFd};
use std::os::unix::fs::FileExt;

/// One scenario, as a line of the branch file gives it.
pub struct Spec {
    pub name: String,
    pub at: Option<f64>,
    pub seconds: f64,
    pub script: Option<String>,
    pub screenshot: Option<String>,
    pub stdout: String,
    pub stderr: String,
    pub coverage: Option<String>,
}

impl Spec {
    fn parse(line: &str, n: usize) -> Result<Spec, String> {
        let j = esp_soc::json::parse_json(line)?;
        let text = |key: &str| j.get(key).and_then(|v| v.as_str()).map(str::to_string);
        let number = |key: &str| j.get(key).map(|v| v.as_f64().filter(|s| s.is_finite() && *s >= 0.0).ok_or(format!("{key} must be a number of seconds"))).transpose();
        Ok(Spec {
            name: text("name").unwrap_or_else(|| format!("line {n}")),
            at: number("at")?,
            seconds: number("seconds")?.ok_or("no seconds")?,
            script: text("script"),
            screenshot: text("screenshot"),
            stdout: text("stdout").ok_or("no stdout file")?,
            stderr: text("stderr").ok_or("no stderr file")?,
            coverage: text("coverage"),
        })
    }
}

/// How far ahead of a branch's first scripted action, or of its end, it leaves the trunk by
/// default, in milliseconds: far more than a scheduling round (a few hundred cycles).
const MARGIN_MS: u64 = 1;

/// The options a trunk cannot have: each child would share their file, their socket or their
/// thread with the others, or they are per branch.
pub fn check_options(web: bool, internet: bool, wifi: bool, record: bool, replay: bool, flash: bool, sd_file: bool, seconds: bool, script: bool, screenshot: bool) -> Result<(), String> {
    let refuse = [(web, "the web UI (--no-web)"), (internet && wifi, "the host's network (--no-internet)"), (record, "--record"), (replay, "--replay"),
                  (flash, "--flash"), (sd_file, "--sd FILE"), (seconds, "--seconds (a branch has its own)"), (script, "--script (a branch has its own)"),
                  (screenshot, "--screenshot (a branch has its own)")];
    match refuse.iter().find(|(given, _)| *given) {
        Some((_, what)) => Err(format!("--branches cannot be combined with {what}")),
        None => Ok(()),
    }
}

/// The trunk's own output: while it runs, its stdout and stderr go to unlinked temporary files,
/// so that each branch's files can begin with what it printed up to the branch point. Dropping
/// it in the trunk puts the original stdout and stderr back.
pub struct Capture { files: [File; 2], saved: [File; 2], pid: u32 }

impl Capture {
    pub fn start() -> Result<Capture, String> {
        let _ = std::io::stdout().flush();
        let temp = |i: usize| -> std::io::Result<File> {
            let path = std::env::temp_dir().join(format!("m5emu-trunk-{}-{i}", std::process::id()));
            let f = std::fs::OpenOptions::new().read(true).write(true).create_new(true).open(&path)?;
            std::fs::remove_file(&path)?;
            Ok(f)
        };
        let files = [temp(1).map_err(|e| format!("trunk output: {e}"))?, temp(2).map_err(|e| format!("trunk output: {e}"))?];
        // SAFETY: dup and dup2 on descriptors this process owns; the new descriptors are owned by the Files.
        let saved = unsafe {
            let (o, e) = (libc::dup(1), libc::dup(2));
            if o < 0 || e < 0 { return Err("cannot duplicate stdout and stderr".into()); }
            libc::dup2(files[0].as_raw_fd(), 1);
            libc::dup2(files[1].as_raw_fd(), 2);
            [File::from_raw_fd(o), File::from_raw_fd(e)]
        };
        Ok(Capture { files, saved, pid: std::process::id() })
    }

    /// A line for whoever started the trunk, on its original stderr.
    fn say(&self, line: &str) { let _ = writeln!(&self.saved[1], "[branch] {line}"); }

    /// In a new child: its stdout and stderr become the branch's files, each starting with what
    /// the trunk wrote to it so far.
    fn divert(&self, spec: &Spec) -> std::io::Result<()> {
        for (i, path) in [&spec.stdout, &spec.stderr].into_iter().enumerate() {
            // the trunk only appends: the file's length is what it wrote
            let len = self.files[i].metadata()?.len();
            let mut out = File::create(path)?;
            let (mut buf, mut at) = (vec![0u8; 1 << 16], 0u64);
            while at < len {
                let n = self.files[i].read_at(&mut buf[..(len - at).min(1 << 16) as usize], at)?;
                if n == 0 { break; }
                out.write_all(&buf[..n])?;
                at += n as u64;
            }
            // SAFETY: replaces this process's descriptor 1 or 2 with one it owns
            if unsafe { libc::dup2(out.as_raw_fd(), i as i32 + 1) } < 0 { return Err(std::io::Error::last_os_error()); }
        }
        Ok(())
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        if std::process::id() != self.pid { return; }
        let _ = std::io::stdout().flush();
        // SAFETY: puts back the descriptors saved in `start`
        unsafe { libc::dup2(self.saved[0].as_raw_fd(), 1); libc::dup2(self.saved[1].as_raw_fd(), 2); }
    }
}

/// What the trunk ended as in this process.
pub enum Role {
    /// the trunk, after every branch ended: how many failed
    Trunk(usize),
    /// a child that is to finish this branch
    Branch(Spec),
}

/// Threads do not survive a fork: a child of a process with more than one would inherit their
/// locks but not them. Linux names them in /proc; elsewhere the options refused are the guard.
fn threads() -> usize { std::fs::read_dir("/proc/self/task").map_or(1, |d| d.count()) }

/// Run the trunk: read the branches, run to each one's point and fork a child for it. At most
/// `jobs` processes run at once, the trunk counted while it runs: with one, the trunk waits for
/// each branch before it goes on. `drive` runs the machine until it pauses at `pause_at` or
/// stops for good.
pub fn trunk<C: Chip>(m: &mut Machine<C>, source: &str, jobs: usize, capture: &Capture,
                      mut drive: impl FnMut(&mut Machine<C>) -> Result<(), String>) -> Result<Role, String> {
    let reader: Box<dyn BufRead> = if source == "-" { Box::new(std::io::BufReader::new(std::io::stdin())) }
        else { Box::new(std::io::BufReader::new(File::open(source).map_err(|e| format!("{source}: {e}"))?)) };
    let hz = C::CPU_HZ as f64;
    let mut live: Vec<(i32, String)> = Vec::new();
    let mut failed = 0;
    let reap = |live: &mut Vec<(i32, String)>, failed: &mut usize| {
        let mut status = 0;
        // SAFETY: waits for any child of this process
        let pid = unsafe { libc::waitpid(-1, &mut status, 0) };
        if pid < 0 && std::io::Error::last_os_error().kind() != std::io::ErrorKind::Interrupted {
            // no child left to wait for: whatever is still listed is lost
            for (_, name) in live.drain(..) { capture.say(&format!("{name}: lost")); *failed += 1; }
            return;
        }
        let Some(i) = live.iter().position(|(p, _)| *p == pid) else { return };
        let (_, name) = live.swap_remove(i);
        let ok = libc::WIFEXITED(status) && libc::WEXITSTATUS(status) == 0;
        if !ok { *failed += 1; }
        let how = if libc::WIFEXITED(status) { format!("exit {}", libc::WEXITSTATUS(status)) } else { format!("signal {}", libc::WTERMSIG(status)) };
        capture.say(&format!("{name}: {how}"));
    };
    for (n, line) in reader.lines().enumerate() {
        let line = line.map_err(|e| format!("{source}: {e}"))?;
        if line.trim().is_empty() || line.trim_start().starts_with('#') { continue; }
        let spec = match Spec::parse(&line, n + 1) {
            Ok(s) => s,
            Err(e) => { capture.say(&format!("{source} line {}: {e}", n + 1)); failed += 1; continue; }
        };
        // the script's first action: parsed here (pin names are the board's), loaded in the child
        let first = match &spec.script {
            None => u64::MAX,
            Some(path) => {
                let text = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"));
                let parsed = text.and_then(|t| m.load_script(&t).map_err(|e| format!("{path}: {e}")));
                let first = m.script.events.first().map_or(u64::MAX, |e| e.0);
                m.script.events.clear();
                m.script.pos = 0;
                if let Err(e) = parsed { capture.say(&format!("{}: {e}", spec.name)); failed += 1; continue; }
                first
            }
        };
        let end = (spec.seconds * hz) as u64;
        let must = first.min(end);
        let at = spec.at.map_or(must.saturating_sub(C::CPU_HZ / 1000 * MARGIN_MS), |s| (s * hz) as u64);
        if at > must {
            capture.say(&format!("{}: at {:.3} s is after its first scripted action or its end ({:.3} s)", spec.name, at as f64 / hz, must as f64 / hz));
            failed += 1;
            continue;
        }
        if m.bus.cycles() < at {
            while live.len() >= jobs.max(1) { reap(&mut live, &mut failed); }
            m.pause_at = at;
            let ran = drive(m);
            m.pause_at = u64::MAX;
            ran?;
        }
        if m.bus.cycles() > must {
            capture.say(&format!("{}: the trunk is at {:.6} s, past its first scripted action or its end ({:.6} s); put it before the branches that pass it",
                                 spec.name, m.seconds(), must as f64 / hz));
            failed += 1;
            continue;
        }
        while live.len() >= jobs.max(1) { reap(&mut live, &mut failed); }
        let _ = std::io::stdout().flush();
        if threads() > 1 { return Err("the process has more than one thread, so it cannot fork".into()); }
        let trunk_pid = std::process::id() as i32;
        // SAFETY: the process has one thread (checked above), so the child is a whole copy of it
        match unsafe { libc::fork() } {
            -1 => return Err(format!("fork: {}", std::io::Error::last_os_error())),
            0 => {
                // a branch ends with its trunk (killed by a timeout, say) rather than run on unseen
                #[cfg(target_os = "linux")]
                // SAFETY: asks for a signal when the parent ends; no memory is involved
                unsafe { libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL); }
                if unsafe { libc::getppid() } != trunk_pid { std::process::exit(1); }
                capture.divert(&spec).map_err(|e| format!("{}: {e}", spec.name))?;
                return Ok(Role::Branch(spec));
            }
            pid => live.push((pid, spec.name)),
        }
    }
    while !live.is_empty() { reap(&mut live, &mut failed); }
    Ok(Role::Trunk(failed))
}
