//! The JIT must not change what firmware does: two machines, one with native code and one
//! interpreting, run the same firmware side by side and are compared after every chunk of
//! instructions, core register by core register. The machines are built exactly as `m5emu`
//! builds them (`Chip`), for every Xtensa SoC.
//!
//! Needs the mask ROMs and firmware images, so it is ignored by default:
//!
//!     M5EMU_ROM=$PWD/rom M5EMU_LOCKSTEP=core2:$PWD/fw.bin[,cores3:$PWD/other.bin] \
//!         cargo test --release -p m5emu --bin m5emu lockstep -- --ignored --nocapture
//!
//! `M5EMU_ROM` is the directory with the ROM ELFs (or one file). `M5EMU_LOCKSTEP_SECONDS`
//! (default 10) is the emulated time per image and timing mode, `M5EMU_LOCKSTEP_CHUNK` (default
//! 1000000) the instructions between comparisons.
use crate::chip::Chip;
use emu_core::Core;
use esp_soc::{Machine, Soc, SocBus};
use xtensa_lx7::Cpu;

fn env(name: &str) -> Option<String> { std::env::var(name).ok().filter(|v| !v.is_empty()) }

/// What a chip needs so that two of its machines repeat each other exactly.
trait Repeatable: Chip + Soc<Core = Cpu> { fn repeatable(_m: &mut Machine<Self>) {} }
impl Repeatable for esp32::Esp32 {
    fn repeatable(m: &mut Machine<Self>) { m.bus.periph.wdev = esp32::periph::Wdev::seeded(1); }
}
impl Repeatable for esp32s3::S3 {}

fn machine<C: Repeatable>(device: &str, image: &[u8], realistic: bool, jit: bool) -> Result<Machine<C>, String> {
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
    C::repeatable(&mut m);
    m.rt.enabled = false;
    let boot = crate::boot_mode(&m);
    m.boot_rom();
    crate::enter(&mut m, boot);
    Ok(m)
}

/// Everything architectural about a core that the two runs must agree on.
fn core_state(c: &Cpu) -> Vec<(String, u64)> {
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
        for ((name, x), (_, y)) in core_state(ca).into_iter().zip(core_state(cb)) {
            if x != y { return Err(format!("chunk {chunk}: core{i} {name} = {x:#x} (jit) != {y:#x} (interpreter); pc {:#010x} / {:#010x}, insns {} / {}", ca.pc, cb.pc, ca.insn_count, cb.insn_count)); }
        }
    }
    Ok(())
}

/// (instructions, of them in compiled blocks)
fn lockstep<C: Repeatable>(device: &str, image: &[u8], realistic: bool, seconds: f64, chunk: u64) -> Result<(u64, u64), String> {
    let mut jit = machine::<C>(device, image, realistic, true)?;
    let mut interp = machine::<C>(device, image, realistic, false)?;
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
    jit.write_tft_png(pa.to_str().unwrap(), 1).map_err(|e| e.to_string())?;
    interp.write_tft_png(pb.to_str().unwrap(), 1).map_err(|e| e.to_string())?;
    let same = std::fs::read(&pa).ok() == std::fs::read(&pb).ok();
    let _ = (std::fs::remove_file(&pa), std::fs::remove_file(&pb));
    if !same { return Err("the displays differ at the end".into()); }
    Ok((jit.insns(), jit.cores.iter().map(|c| c.blocks.jit_instructions).sum()))
}

#[test]
#[ignore = "needs the mask ROMs (M5EMU_ROM) and firmware (M5EMU_LOCKSTEP=device:image,...)"]
fn jit_and_interpreter_run_firmware_identically() {
    let seconds: f64 = env("M5EMU_LOCKSTEP_SECONDS").map_or(10.0, |s| s.parse().unwrap());
    let chunk: u64 = env("M5EMU_LOCKSTEP_CHUNK").map_or(1_000_000, |s| s.parse().unwrap());
    let mut failures = Vec::new();
    for item in env("M5EMU_LOCKSTEP").expect("M5EMU_LOCKSTEP").split(',') {
        let (device, path) = item.split_once(':').expect("device:image");
        let image = std::fs::read(path).unwrap_or_else(|e| panic!("{path}: {e}"));
        let soc = crate::devices::find(device).unwrap_or_else(|| panic!("no device {device}")).info.chip.soc.clone();
        for realistic in [false, true] {
            let mode = if realistic { "realistic" } else { "ideal" };
            let result = match soc.as_str() {
                "esp32" => lockstep::<esp32::Esp32>(device, &image, realistic, seconds, chunk),
                "esp32s3" => lockstep::<esp32s3::S3>(device, &image, realistic, seconds, chunk),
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
