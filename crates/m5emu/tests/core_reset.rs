//! A reset pulse for the second core: firmware sets the reset bit and clears it at once, or writes a
//! bit that clears itself, and the core starts again (esp-hal's `start_app_core`).
use emu_core::Bus;
use esp_soc::{Machine, Soc};

const MAC: [u8; 6] = [2, 0, 0, 0, 0, 1];

/// Release core 1 with `release`, let both cores loop in place at `ram`, then write `pulse`:
/// whether core 1 kept its place before, and after it.
fn kept<S: Soc>(mut m: Machine<S>, ram: u32, idle: u32, release: &[(u32, u32)], pulse: &[(u32, u32)], place: impl Fn(&mut S::Core), at: impl Fn(&S::Core) -> bool) -> [bool; 2] {
    m.bus.write32(ram, idle).unwrap();
    place(&mut m.cores[0]);
    for &(a, v) in release { m.bus.write32(a, v).unwrap(); }
    m.run(1);
    place(&mut m.cores[1]);
    m.run(1000);
    let before = at(&m.cores[1]);
    for &(a, v) in pulse { m.bus.write32(a, v).unwrap(); }
    m.run(1);
    [before, at(&m.cores[1])]
}

/// An interrupt line that is up while the core restarts is still up afterwards: a FROM_CPU interrupt
/// for it, posted before the reset (esp-hal's test ipc_run_pending_at_app_core_stop_ends_offline).
#[test]
fn an_interrupt_line_stays_up_across_the_second_cores_reset() {
    let mut m = esp32s3::machine(MAC);
    m.bus.write32(0x4037_8000, 0x00ff_ff06).unwrap();
    m.cores[0].pc = 0x4037_8000;
    m.bus.write32(0x600c_2800 + 4 * 80, 1).unwrap();         // CORE_1 FROM_CPU_INTR1 on line 1
    m.bus.write32(0x600c_0000, 2).unwrap();
    m.bus.write32(0x600c_0034, 1).unwrap();                  // SYSTEM_CPU_INTR_FROM_CPU_1
    m.run(1);
    assert_eq!(m.cores[1].interrupt & 2, 2);
    for v in [6, 2] { m.bus.write32(0x600c_0000, v).unwrap(); }
    m.run(1);
    assert_eq!(m.cores[1].interrupt & 2, 2);
}

/// A core's CLIC is part of the core: an interrupt enabled before the reset is not after it.
#[test]
fn the_second_cores_interrupt_controller_starts_anew() {
    let mut m = esp32p4::machine::<true>(MAC, 4 << 20, 0);
    m.bus.write32(0x4ff4_0000, 0x0000_006f).unwrap();
    m.cores[0].pc = 0x4ff4_0000;
    m.run(1);
    m.bus.periph.clic[1].write(0x1000 + 20 * 4, 1 << 8 | 0x20 << 24);
    assert_ne!(m.bus.periph.clic[1].read(0x1000 + 20 * 4) & 1 << 8, 0);
    m.bus.write32(0x5011_1014, 1 << 29).unwrap();
    m.run(1);
    assert_eq!(m.bus.periph.clic[1].read(0x1000 + 20 * 4) & 1 << 8, 0);
}

#[test]
fn a_reset_pulse_restarts_the_second_core() {
    /// `j .` of the Xtensa and of RISC-V.
    const XTENSA: u32 = 0x00ff_ff06;
    const RISCV: u32 = 0x0000_006f;
    let xtensa = |ram: u32| (move |c: &mut xtensa_lx7::Cpu| c.pc = ram, move |c: &xtensa_lx7::Cpu| c.pc == ram);
    let riscv = |ram: u32| (move |c: &mut riscv_rv32::Cpu| c.pc = ram, move |c: &riscv_rv32::Cpu| c.pc == ram);

    // SYSTEM_CORE_1_CONTROL_0: CLKGATE_EN 1, RESETING 2; RTC_CNTL_OPTIONS0.SW_APPCPU_RST 4
    for pulse in [&[(0x600c_0000, 6), (0x600c_0000, 2)][..], &[(0x6000_8000, 1 << 4)]] {
        let (place, at) = xtensa(0x4037_8000);
        assert_eq!(kept(esp32s3::machine(MAC), 0x4037_8000, XTENSA, &[(0x600c_0000, 2)], pulse, place, at), [true, false], "esp32s3");
    }
    // DPORT_APPCPU_CTRL_A.APPCPU_RESETTING, _B.APPCPU_CLKGATE_EN; RTC_CNTL_OPTIONS0.SW_APPCPU_RST 4
    for pulse in [&[(0x3ff0_002c, 1), (0x3ff0_002c, 0)][..], &[(0x3ff4_8000, 1 << 4)]] {
        let (place, at) = xtensa(0x4008_0000);
        assert_eq!(kept(esp32::machine(MAC), 0x4008_0000, XTENSA, &[(0x3ff0_0030, 1), (0x3ff0_002c, 0)], pulse, place, at), [true, false], "esp32");
    }
    // LP_AONCLKRST_HPCPU_RESET_CTRL0.HPCORE1_SW_RESET 29
    let (place, at) = riscv(0x4ff4_0000);
    assert_eq!(kept(esp32p4::machine::<true>(MAC, 4 << 20, 0), 0x4ff4_0000, RISCV, &[], &[(0x5011_1014, 1 << 29)], place, at), [true, false], "esp32p4");
    // HP_SYS_CLKRST_HPCORE1_CTRL0: clock 1, reset 2; LP_AONCLKRST_HPCORE1_RESET_CTRL.HPCORE1_SW_RESET 20
    let (place, at) = riscv(0x2f01_0000);
    assert_eq!(kept(esp32s31::machine(MAC, 4 << 20, 0), 0x2f01_0000, RISCV, &[(0x2058_7020, 2)], &[(0x2070_1040, 1 << 20)], place, at), [true, false], "esp32s31");
}
