//! What a run that a signal ends leaves behind: SIGSEGV, SIGBUS or SIGILL in m5emu is a bug in
//! unsafe code (the JIT's code memory, the host pointers generated code is handed, raw copies),
//! and such a crash can come once in a hundred runs (`tests/stress.rs`). Before the process dies
//! of the signal as it would have (so its exit status still says which), this prints one report
//! on stderr: the signal, the faulting address, the instruction pointer and whether it lies in
//! generated code (an anonymous executable mapping), the registers, and around an instruction
//! pointer in generated code the bytes there (`objdump -D -b binary -m i386:x86-64` reads them),
//! the return address the last call left below the stack pointer, and the code at registers that
//! point into generated code.
//!
//! The handler formats text and reads `/proc/self/maps`, which a signal handler should not; it
//! only runs when the process is lost anyway. It runs on a stack of its own, so a stack
//! overflow is reported too (its faulting address lies just below the stack pointer).

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
extern "C" fn report(sig: libc::c_int, info: *mut libc::siginfo_t, ctx: *mut libc::c_void) {
    // SAFETY: the kernel hands a valid siginfo and ucontext to an SA_SIGINFO handler; the code
    // bytes are read only from inside a mapping /proc/self/maps lists as readable.
    unsafe {
        let addr = (*info).si_addr() as usize;
        let g = &(*(ctx as *mut libc::ucontext_t)).uc_mcontext.gregs;
        let (rip, rsp) = (g[libc::REG_RIP as usize] as usize, g[libc::REG_RSP as usize] as usize);
        let maps = std::fs::read_to_string("/proc/self/maps").unwrap_or_default();
        // (start, end, permissions, path) of the mapping holding `a`
        let mapping = |a: usize| maps.lines().find_map(|l| {
            let mut f = l.split_whitespace();
            let (lo, hi) = f.next()?.split_once('-')?;
            let (lo, hi) = (usize::from_str_radix(lo, 16).ok()?, usize::from_str_radix(hi, 16).ok()?);
            let perms = f.next()?.to_string();
            let path = f.nth(3).unwrap_or("").to_string();
            (lo..hi).contains(&a).then_some((lo, hi, perms, path))
        });
        let at_rip = mapping(rip);
        let generated = at_rip.as_ref().is_some_and(|(_, _, p, path)| p.contains('x') && path.is_empty());
        let mut s = format!("m5emu: signal {sig} at {addr:#x}, instruction {rip:#x} {}\n",
            match &at_rip { _ if generated => "in generated code".to_string(), Some((_, _, _, path)) => format!("in {path}"), None => "outside any mapping".into() });
        if addr < rsp && rsp - addr < 1 << 20 { s += "m5emu: the fault lies just below the stack pointer: a stack overflow\n"; }
        let names = ["r8", "r9", "r10", "r11", "r12", "r13", "r14", "r15", "rdi", "rsi", "rbp", "rbx", "rdx", "rax", "rcx", "rsp", "rip"];
        s += "m5emu: registers";
        for (i, n) in names.iter().enumerate() { s += &format!(" {n}={:#x}", g[i]); }
        s += "\n";
        if let (true, Some((lo, hi, _, _))) = (generated, at_rip) {
            let (from, to) = (rip.saturating_sub(160).max(lo), (rip + 32).min(hi));
            let bytes = std::slice::from_raw_parts(from as *const u8, to - from);
            s += &format!("m5emu: code from {from:#x}: ");
            for b in bytes { s += &format!("{b:02x}"); }
            s += "\n";
        }
        // what the last call left below the stack pointer (its return address), and generated
        // code at the registers that point into some
        if mapping(rsp - 8).is_some() { s += &format!("m5emu: [rsp-8] {:#x}\n", *((rsp - 8) as *const u64)); }
        for (i, n) in names.iter().enumerate() {
            let v = g[i] as usize;
            if let Some((lo, hi, p, path)) = mapping(v).filter(|_| v != rip) {
                if p.contains('x') && path.is_empty() {
                    let (from, to) = (v.saturating_sub(32).max(lo), (v + 32).min(hi));
                    s += &format!("m5emu: {n} points into generated code; from {from:#x}: ");
                    for b in std::slice::from_raw_parts(from as *const u8, to - from) { s += &format!("{b:02x}"); }
                    s += "\n";
                }
            }
        }
        libc::write(2, s.as_ptr() as *const libc::c_void, s.len());
        // die of the signal, as without the handler
        libc::signal(sig, libc::SIG_DFL);
        libc::raise(sig);
    }
}

/// Install the report for SIGSEGV, SIGBUS and SIGILL.
pub fn install() {
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    // SAFETY: the alternate stack is leaked, so it outlives the process; the action is a plain
    // SA_SIGINFO handler on it.
    unsafe {
        let stack: &'static mut [u8] = vec![0u8; 256 << 10].leak();
        let ss = libc::stack_t { ss_sp: stack.as_mut_ptr() as *mut libc::c_void, ss_flags: 0, ss_size: stack.len() };
        libc::sigaltstack(&ss, std::ptr::null_mut());
        let mut sa: libc::sigaction = std::mem::zeroed();
        sa.sa_sigaction = report as *const () as usize;
        sa.sa_flags = libc::SA_SIGINFO | libc::SA_ONSTACK;
        for sig in [libc::SIGSEGV, libc::SIGBUS, libc::SIGILL] { libc::sigaction(sig, &sa, std::ptr::null_mut()); }
    }
}
