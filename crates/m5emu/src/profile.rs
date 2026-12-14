//! `--profile-jit` (feature `profile`): where the host time of a run goes. A thread samples the
//! run loop's phase mark (`emu_core::prof`) every 50 µs, and a SIGPROF timer samples the
//! instruction pointer, which is attributed to the compiled block and guest op it falls in
//! (`xtensa_lx7::jit::LAYOUT`). Both are development tools, not part of a normal build.
use emu_core::prof::{NAMES, PHASE};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;

const IPS: usize = 1 << 20;
static IP: [AtomicU64; IPS] = [const { AtomicU64::new(0) }; IPS];
static N_IP: AtomicUsize = AtomicUsize::new(0);

extern "C" fn on_sigprof(_sig: i32, _info: *mut libc::siginfo_t, ctx: *mut libc::c_void) {
    // SAFETY: the kernel passes the interrupted context of this thread.
    #[cfg(target_arch = "x86_64")]
    let ip = unsafe { (*(ctx as *mut libc::ucontext_t)).uc_mcontext.gregs[libc::REG_RIP as usize] } as u64;
    #[cfg(not(target_arch = "x86_64"))]
    let ip = { let _ = ctx; 0 };
    let i = N_IP.fetch_add(1, Ordering::Relaxed);
    if i < IPS { IP[i].store(ip, Ordering::Relaxed); }
}

pub struct Profiler { stop: Arc<AtomicBool>, counts: Arc<[AtomicU64; 16]>, sampler: Option<std::thread::JoinHandle<()>> }

impl Profiler {
    pub fn start() -> Profiler {
        let stop = Arc::new(AtomicBool::new(false));
        let counts: Arc<[AtomicU64; 16]> = Arc::new([const { AtomicU64::new(0) }; 16]);
        let (s, c) = (stop.clone(), counts.clone());
        let sampler = std::thread::spawn(move || while !s.load(Ordering::Relaxed) {
            c[(PHASE.load(Ordering::Relaxed) as usize).min(15)].fetch_add(1, Ordering::Relaxed);
            std::thread::sleep(std::time::Duration::from_micros(50));
        });
        // SAFETY: installs a handler that only stores into atomics, then a process CPU-time timer.
        unsafe {
            let mut sa: libc::sigaction = std::mem::zeroed();
            sa.sa_sigaction = on_sigprof as *const () as usize;
            sa.sa_flags = libc::SA_SIGINFO | libc::SA_RESTART;
            libc::sigaction(libc::SIGPROF, &sa, std::ptr::null_mut());
            let t = libc::timeval { tv_sec: 0, tv_usec: 100 };
            libc::setitimer(libc::ITIMER_PROF, &libc::itimerval { it_interval: t, it_value: t }, std::ptr::null_mut());
        }
        Profiler { stop, counts, sampler: Some(sampler) }
    }

    pub fn report(mut self) -> String {
        // SAFETY: stops the timer installed by `start`.
        unsafe { libc::setitimer(libc::ITIMER_PROF, &std::mem::zeroed(), std::ptr::null_mut()); }
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.sampler.take() { let _ = t.join(); }
        let total: u64 = self.counts.iter().map(|c| c.load(Ordering::Relaxed)).sum::<u64>().max(1);
        let mut out = format!("[prof] host time by phase ({total} samples):\n");
        for (i, name) in NAMES.iter().enumerate() {
            let n = self.counts[i].load(Ordering::Relaxed);
            if n > 0 { out += &format!("[prof] {:5.1} %  {name}\n", n as f64 * 100.0 / total as f64); }
        }
        // the instruction pointers that fell into generated code, by region and guest op
        let mut layout = xtensa_lx7::jit::LAYOUT.lock().unwrap().clone();
        layout.sort_by_key(|l| l.0);
        let n = N_IP.load(Ordering::Relaxed).min(IPS);
        let (mut generated, mut by) = (0u64, std::collections::HashMap::<String, u64>::new());
        for slot in IP.iter().take(n) {
            let ip = slot.load(Ordering::Relaxed) as usize;
            let k = layout.partition_point(|l| l.0 <= ip);
            if k == 0 || ip >= layout[k - 1].3 { continue; }
            let (_, body, tail, _, ops) = &layout[k - 1];
            generated += 1;
            let what = if ip < *body { "dispatch entry".to_string() } else if ip >= *tail { "exits, links, out-of-line paths".to_string() }
                       else { let j = ops.partition_point(|o| o.1 <= ip - body); format!("op {}", ops[j.saturating_sub(1)].0) };
            *by.entry(what).or_default() += 1;
        }
        out += &format!("[prof] {generated} of {n} instruction-pointer samples in generated code ({:.1} %), by where:\n", generated as f64 * 100.0 / n.max(1) as f64);
        let mut v: Vec<_> = by.into_iter().collect();
        v.sort_by_key(|x| std::cmp::Reverse(x.1));
        for (what, k) in v.iter().take(25) { out += &format!("[prof] {:5.1} %  {what}\n", *k as f64 * 100.0 / generated.max(1) as f64); }
        out
    }
}
