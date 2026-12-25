//! The CLINT's machine software interrupt on every SoC that has one: esp-hal's scheduler switches
//! tasks by it, and its cores of the ESP32-P4 and S31 call each other by it.
use emu_core::Bus;
use esp_soc::{Machine, Soc};
use riscv_rv32::Cpu;

/// `start: sw x6,(x5); nop; nop; addi a1,a1,1; j start`, and the handler `sw x0,(x5); addi a2,a2,1; mret`.
const PROGRAM: [u32; 8] = [0x0062_a023, 0x13, 0x13, 0x0015_8593, 0xff1f_f06f, 0x0002_a023, 0x0016_0613, 0x3020_0073];

/// A thousand rounds of raising the interrupt at `msip`: (rounds, interrupts).
fn rounds<S: Soc<Core = Cpu>>(mut m: Machine<S>, ram: u32, msip: u32, setup: impl Fn(&mut Machine<S>)) -> (u32, u32) {
    // the handler where a CLIC (the base) and a plain hart (4 * 3) enter; the loop at +0x40
    for (i, w) in PROGRAM[5..].iter().enumerate() { for at in [0, 12] { m.bus.write32(ram + at + 4 * i as u32, *w).unwrap(); } }
    for (i, w) in PROGRAM[..5].iter().enumerate() { m.bus.write32(ram + 0x40 + 4 * i as u32, *w).unwrap(); }
    let cpu = &mut m.cores[0];
    (cpu.pc, cpu.x[5], cpu.x[6]) = (ram + 0x40, msip, 1);
    cpu.mtvec = ram | if cpu.clic { 3 } else { 1 };
    cpu.mstatus |= 1 << 3;
    setup(&mut m);
    while m.cores[0].x[11] < 1000 { m.run(100); }
    (m.cores[0].x[11], m.cores[0].x[12])
}

#[test]
fn msip_interrupts_the_core() {
    const MAC: [u8; 6] = [2, 0, 0, 0, 0, 1];
    /// CLIC interrupt 3: enabled, level 1.
    const CTL: u32 = 0x100c;
    let on = 1 << 8 | 0x20 << 24;
    let near = |name: &str, (rounds, taken): (u32, u32)| assert!(taken.abs_diff(rounds) <= 1, "{name}: {taken} interrupts in {rounds} rounds");
    near("esp32c5", rounds(esp32c5::machine(MAC, 4 << 20, 0), 0x4081_0000, 0x2000_0000, |m| m.bus.write32(0x2080_0000 + CTL, on).unwrap()));
    near("esp32p4", rounds(esp32p4::machine::<true>(MAC, 4 << 20, 0), 0x4ff4_0000, 0x2000_0000, |m| m.bus.write32(0x2080_0000 + CTL, on).unwrap()));
    near("esp32s31", rounds(esp32s31::machine(MAC, 4 << 20, 0), 0x2f01_0000, 0x1000_0000, |m| m.bus.write32(0x1080_0000 + CTL, on).unwrap()));
    // the C6's hart has no CLIC: `mie` enables the interrupt, the PLIC's threshold does not mask it
    let c6 = |mie: u32| rounds(esp32c6::machine(MAC, 4 << 20), 0x4081_0000, 0x2000_1800, move |m| {
        m.cores[0].mie = mie;
        m.bus.write32(0x2000_1090, 0xff).unwrap();
    });
    near("esp32c6", c6(1 << 3));
    assert_eq!(c6(!(1 << 3)).1, 0);
}

/// Each core of the P4 reaches its own CLINT at 0x20000000 and the other's 64 KB above (TRM table 2.8-2).
#[test]
fn a_core_interrupts_the_other() {
    let mut bus = esp32p4::bus::SocBus::new(4 << 20, 0, [0; 6], (3, 0));
    for core in 0..2 {
        bus.note_core(core);
        bus.write32(0x2080_100c, 1 << 8 | 0x20 << 24).unwrap();
    }
    for (core, other) in [(0usize, 1usize), (1, 0)] {
        let pending = |bus: &mut esp32p4::bus::SocBus| { bus.periph.refresh_lines(); [0, 1].map(|c| bus.periph.clic[c].pending().map(|i| i & 0xfff)) };
        bus.note_core(core as u32);
        bus.write32(0x2001_0000, 1).unwrap();
        assert_eq!((pending(&mut bus)[core], pending(&mut bus)[other]), (None, Some(3)));
        bus.note_core(other as u32);
        assert_eq!(bus.read32(0x2000_0000).unwrap(), 1);
        bus.write32(0x2000_0000, 0).unwrap();
        assert_eq!(pending(&mut bus), [None, None]);
    }
}
