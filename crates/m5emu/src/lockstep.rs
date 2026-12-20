//! The JIT must not change what firmware does: two machines, one with native code and one
//! interpreting, run the same firmware side by side and are compared after every chunk of
//! instructions, core register by core register. The machines are built exactly as `m5emu`
//! builds them (`Chip`), for every SoC: the Xtensa ones, and the RISC-V ones (C5, C6, P4), with
//! the board's co-processor when one is given (its own JIT on or off with the main chip's).
//!
//! Needs the mask ROMs and firmware images, so it is ignored by default:
//!
//!     M5EMU_ROM=$PWD/rom M5EMU_LOCKSTEP=core2:$PWD/fw.bin[,cores3:$PWD/other.bin][,board:$PWD/main.bin:$PWD/coproc.bin] \
//!         cargo test --release -p m5emu --bin m5emu lockstep -- --ignored --nocapture
//!
//! With `M5EMU_LOCKSTEP_EAGER=1` the interpreting machine also delivers device time at every
//! round instead of lazily (`esp_soc::devtime`), which checks the lazy device time of the RISC-V
//! buses as well.
//!
//! `M5EMU_ROM` is the directory with the ROM ELFs (or one file). `M5EMU_LOCKSTEP_SECONDS`
//! (default 10) is the emulated time per image and timing mode, `M5EMU_LOCKSTEP_CHUNK` (default
//! 1000000) the instructions between comparisons.
use crate::chip::Chip;
use emu_core::Core;
use esp_soc::{Machine, Soc, SocBus};

fn env(name: &str) -> Option<String> { std::env::var(name).ok().filter(|v| !v.is_empty()) }

/// A core whose architectural state two runs must agree on.
trait LockCore: Core {
    fn state(&self) -> Vec<(String, u64)>;
    fn pc_insns(&self) -> (u32, u64);
    /// instructions retired in compiled blocks
    fn compiled_insns(&self) -> u64;
}

/// What a chip needs so that two of its machines repeat each other exactly.
trait Repeatable: Chip + Soc<Core: LockCore> { fn repeatable(_m: &mut Machine<Self>) {} }
impl Repeatable for esp32::Esp32 {
    fn repeatable(m: &mut Machine<Self>) { m.bus.periph.wdev = esp32::periph::Wdev::seeded(1); }
}
impl Repeatable for esp32s3::S3 {}
/// The RISC-V chips draw their randomness from the world's seed.
impl Repeatable for esp32c3::C3 {}
impl Repeatable for esp32c5::C5 {}
impl Repeatable for esp32c6::C6 {}
impl Repeatable for esp32p4::P4 {}
impl Repeatable for esp32p4::P4X {}
impl Repeatable for esp32s31::S31 {}

/// The same world (seed, epoch) for both machines.
fn clock() -> world::Clock { world::Clock::new(1, 1_765_200_000_000) }

fn machine<C: Repeatable>(device: &str, image: &[u8], coproc: Option<&[u8]>, realistic: bool, jit: bool) -> Result<Machine<C>, String> {
    // M5EMU_LOCKSTEP_EAGER: the interpreting machine also delivers device time at every round
    // (`esp_soc::devtime`), so the run also checks lazy device time against per-round delivery
    let eager = !jit && env("M5EMU_LOCKSTEP_EAGER").is_some();
    if eager { std::env::set_var("M5EMU_EAGER_DEVICES", "1"); }
    let m = build_machine::<C>(device, image, coproc, realistic, jit);
    if eager { std::env::remove_var("M5EMU_EAGER_DEVICES"); }
    m
}

fn build_machine<C: Repeatable>(device: &str, image: &[u8], coproc: Option<&[u8]>, realistic: bool, jit: bool) -> Result<Machine<C>, String> {
    let device = crate::devices::find(device).ok_or_else(|| format!("no device {device}"))?;
    let rom = crate::find_rom(env("M5EMU_ROM").as_deref(), C::ROM_ELF)?;
    let board = (device.build)();
    let mut m = C::machine([0x24, 0x0a, 0xc4, 0x12, 0x34, 0x56], &device.info.chip, board)?;
    if realistic { C::realistic_timing(&mut m, true)?; }
    for core in &mut m.cores { core.set_jit(jit); }
    m.load_rom(&rom)?;
    crate::write_image(&mut m, None, image)?;
    // the clock chip starts at the host's time: give both machines the same one
    let rtc = esp_soc::json::parse_json("{\"t\":\"rtc\",\"unix\":1765200000}")?;
    let _ = m.bus.board().host_command(&rtc);
    m.bus.set_world(&clock());
    if let Some(fw) = coproc {
        let w = m.bus.board_ref().coprocessor().ok_or_else(|| format!("{} has no co-processor", device.id()))?;
        let (cp, card) = crate::coproc::build(&w, fw, env("M5EMU_ROM").as_deref(), [0x24, 0x0a, 0xc4, 0x12, 0x34, 0xd6], &clock(), None, jit)?;
        C::attach_coprocessor(&mut m, cp, card, &w)?;
    }
    C::repeatable(&mut m);
    m.rt.enabled = false;
    let boot = crate::boot_mode(&m);
    m.boot_rom();
    crate::enter(&mut m, boot);
    Ok(m)
}

impl LockCore for xtensa_lx7::Cpu {
    fn state(&self) -> Vec<(String, u64)> { xtensa_state(self) }
    fn pc_insns(&self) -> (u32, u64) { (self.pc, self.insn_count) }
    fn compiled_insns(&self) -> u64 { self.blocks.jit_instructions }
}

impl LockCore for riscv_rv32::Cpu {
    fn state(&self) -> Vec<(String, u64)> {
        let c = self;
        let mut v: Vec<(String, u64)> = vec![
            ("pc".into(), c.pc as u64), ("mstatus".into(), c.mstatus as u64), ("mtvec".into(), c.mtvec as u64), ("mepc".into(), c.mepc as u64),
            ("mcause".into(), c.mcause as u64), ("mtval".into(), c.mtval as u64), ("mie".into(), c.mie as u64), ("mscratch".into(), c.mscratch as u64),
            ("insn_count".into(), c.insn_count), ("retired_count".into(), c.retired_count), ("cycle_count".into(), c.cycle_count),
            ("cycle_base".into(), c.cycle_base), ("instret_base".into(), c.instret_base), ("waiting".into(), c.waiting as u64),
            ("mtvt".into(), c.mtvt as u64), ("mintthresh".into(), c.mintthresh as u64), ("mil".into(), c.mil as u64), ("mpil".into(), c.mpil as u64),
            ("minhv".into(), c.minhv as u64), ("fcsr".into(), c.fcsr as u64), ("jvt".into(), c.jvt as u64), ("hwlp_state".into(), c.hwlp_state as u64),
            ("reservation".into(), c.reservation.map_or(u64::MAX, |(a, v)| (a as u64) << 32 | v as u64)), ("pie_state".into(), c.pie_state as u64),
            ("ext_ill".into(), c.ext_ill as u64),
        ];
        v.extend(c.x.iter().enumerate().map(|(i, &x)| (format!("x{i}"), x as u64)));
        v.extend(c.f.iter().enumerate().map(|(i, &x)| (format!("f{i}"), x as u64)));
        v.extend(c.hwlp.iter().flatten().enumerate().map(|(i, &x)| (format!("hwlp{i}"), x as u64)));
        v
    }
    fn pc_insns(&self) -> (u32, u64) { (self.pc, self.insn_count) }
    fn compiled_insns(&self) -> u64 { self.blocks.jit_instructions }
}

/// Everything architectural about an Xtensa core that the two runs must agree on.
fn xtensa_state(c: &xtensa_lx7::Cpu) -> Vec<(String, u64)> {
    let mut v: Vec<(String, u64)> = vec![
        ("pc".into(), c.pc as u64), ("ps".into(), c.ps as u64), ("windowbase".into(), c.windowbase as u64),
        ("windowstart".into(), c.windowstart as u64), ("sar".into(), c.sar as u64), ("lbeg".into(), c.lbeg as u64),
        ("lend".into(), c.lend as u64), ("lcount".into(), c.lcount as u64), ("br".into(), c.br as u64),
        ("ccount".into(), c.ccount as u64), ("insn_count".into(), c.insn_count), ("interrupt".into(), c.interrupt as u64),
        ("intenable".into(), c.intenable as u64), ("exccause".into(), c.exccause as u64), ("excvaddr".into(), c.excvaddr as u64),
        ("waiting".into(), c.waiting as u64), ("timing_extra".into(), c.timing_extra as u64),
        ("accx".into(), (c.accx[0] as u64) << 32 | c.accx[1] as u64), ("sar_byte".into(), c.sar_byte as u64),
    ];
    v.extend(c.ar.iter().enumerate().map(|(i, &x)| (format!("ar[{i}]"), x as u64)));
    v.extend(c.fr.iter().enumerate().map(|(i, &x)| (format!("f{i}"), x as u64)));
    v.extend(c.epc.iter().enumerate().map(|(i, &x)| (format!("epc{i}"), x as u64)));
    v.extend(c.qr.iter().enumerate().flat_map(|(i, &x)| [(format!("q{i}.lo"), x as u64), (format!("q{i}.hi"), (x >> 64) as u64)]));
    v
}

fn compare<C: Repeatable>(chunk: u64, a: &Machine<C>, b: &Machine<C>) -> Result<(), String> {
    if a.bus.cycles() != b.bus.cycles() { return Err(format!("chunk {chunk}: bus cycles {} (jit) != {} (interpreter)", a.bus.cycles(), b.bus.cycles())); }
    for (i, (ca, cb)) in a.cores.iter().zip(&b.cores).enumerate() {
        for ((name, x), (_, y)) in ca.state().into_iter().zip(cb.state()) {
            let ((pa, na), (pb, nb)) = (ca.pc_insns(), cb.pc_insns());
            if x != y { return Err(format!("chunk {chunk}: core{i} {name} = {x:#x} (jit) != {y:#x} (interpreter); pc {pa:#010x} / {pb:#010x}, insns {na} / {nb}")); }
        }
    }
    Ok(())
}

/// (instructions, of them in compiled blocks)
fn lockstep<C: Repeatable>(device: &str, image: &[u8], coproc: Option<&[u8]>, realistic: bool, seconds: f64, chunk: u64) -> Result<(u64, u64), String> {
    let mut jit = machine::<C>(device, image, coproc, realistic, true)?;
    let mut interp = machine::<C>(device, image, coproc, realistic, false)?;
    let limit = (seconds * C::CPU_HZ as f64) as u64;
    jit.max_cycles = limit; interp.max_cycles = limit;
    let mut n = 0;
    while jit.bus.cycles() < limit {
        let (sa, sb) = (jit.run(chunk), interp.run(chunk));
        n += 1;
        compare(n, &jit, &interp)?;
        if format!("{sa:?}") != format!("{sb:?}") { return Err(format!("chunk {n}: stopped with {sa:?} (jit) and {sb:?} (interpreter)")); }
        match sa {
            esp_soc::Stop::MaxInsns | esp_soc::Stop::Halted => {}
            // a chip reset, as m5emu handles it
            esp_soc::Stop::SwReset => for m in [&mut jit, &mut interp] {
                m.take_button_reset();
                m.reboot();
                // a reboot re-creates the peripherals, the random number generator among them
                C::repeatable(m);
                if realistic { C::realistic_timing(m, false)?; }
                let boot = crate::boot_mode(m);
                crate::enter(m, boot);
            },
            _ => break,
        }
    }
    let dir = std::env::temp_dir();
    let (pa, pb) = (dir.join(format!("lockstep-jit-{}.png", std::process::id())), dir.join(format!("lockstep-int-{}.png", std::process::id())));
    // a board without a display has nothing to compare there
    let (ra, rb) = (jit.write_tft_png(pa.to_str().unwrap(), 1).map_err(|e| e.to_string()), interp.write_tft_png(pb.to_str().unwrap(), 1).map_err(|e| e.to_string()));
    if let (Err(a), Err(b)) = (&ra, &rb) { if a == b { return Ok((jit.insns(), jit.cores.iter().map(|c| c.compiled_insns()).sum())); } }
    ra?; rb?;
    let same = std::fs::read(&pa).ok() == std::fs::read(&pb).ok();
    let _ = (std::fs::remove_file(&pa), std::fs::remove_file(&pb));
    if !same { return Err("the displays differ at the end".into()); }
    Ok((jit.insns(), jit.cores.iter().map(|c| c.compiled_insns()).sum()))
}

#[test]
#[ignore = "needs the mask ROMs (M5EMU_ROM) and firmware (M5EMU_LOCKSTEP=device:image,...)"]
fn jit_and_interpreter_run_firmware_identically() {
    let seconds: f64 = env("M5EMU_LOCKSTEP_SECONDS").map_or(10.0, |s| s.parse().unwrap());
    let chunk: u64 = env("M5EMU_LOCKSTEP_CHUNK").map_or(1_000_000, |s| s.parse().unwrap());
    let mut failures = Vec::new();
    for item in env("M5EMU_LOCKSTEP").expect("M5EMU_LOCKSTEP").split(',') {
        let mut parts = item.split(':');
        let (device, path) = (parts.next().unwrap(), parts.next().expect("device:image[:coprocessor image]"));
        let image = std::fs::read(path).unwrap_or_else(|e| panic!("{path}: {e}"));
        let coproc = parts.next().map(|p| std::fs::read(p).unwrap_or_else(|e| panic!("{p}: {e}")));
        let info = &crate::devices::find(device).unwrap_or_else(|| panic!("no device {device}")).info.chip;
        let (soc, p4x) = (info.soc.clone(), info.package.contains("P4X"));
        // the RISC-V chips have one timing mode
        let modes: &[bool] = if soc.starts_with("esp32c") || soc == "esp32p4" || soc == "esp32s31" { &[false] } else { &[false, true] };
        for &realistic in modes {
            let mode = if realistic { "realistic" } else { "ideal" };
            let co = coproc.as_deref();
            let result = match soc.as_str() {
                "esp32" => lockstep::<esp32::Esp32>(device, &image, co, realistic, seconds, chunk),
                "esp32s3" => lockstep::<esp32s3::S3>(device, &image, co, realistic, seconds, chunk),
                "esp32c3" => lockstep::<esp32c3::C3>(device, &image, co, realistic, seconds, chunk),
                "esp32c5" => lockstep::<esp32c5::C5>(device, &image, co, realistic, seconds, chunk),
                "esp32c6" => lockstep::<esp32c6::C6>(device, &image, co, realistic, seconds, chunk),
                "esp32p4" if p4x => lockstep::<esp32p4::P4X>(device, &image, co, realistic, seconds, chunk),
                "esp32p4" => lockstep::<esp32p4::P4>(device, &image, co, realistic, seconds, chunk),
                "esp32s31" => lockstep::<esp32s31::S31>(device, &image, co, realistic, seconds, chunk),
                other => Err(format!("no JIT for {other}")),
            };
            match result {
                Ok((insns, compiled)) => eprintln!("{device} {path} {mode}: identical over {insns} instructions, {compiled} of them in compiled blocks"),
                Err(e) => { eprintln!("{device} {path} {mode}: {e}"); failures.push(format!("{path} {mode}: {e}")); }
            }
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}
