//! The ESP32-P4 as a `Soc`: two RV32IMAFC cores, each with a CLIC, on `bus::SocBus`.
use crate::bus::{SocBus, FLASH_HIGH, FLASH_LOW, FLASH_VALID, MMU_ENTRIES};
use crate::periph::{self, src};
use esp_periph::Misc;
use esp_soc::{BoardModel, CoreState, Soc};
use riscv_rv32::Cpu;

/// The P4; `V3` selects silicon v3.x, which has its own mask ROM (`esp32p4_rev300_rom.elf`)
/// and runs the `p4x` builds (bit manipulation, PIE `xespv2p2`).
#[derive(emu_snap::Snap)]
pub struct P4Chip<const V3: bool>;
/// Silicon before v3 (v1.x).
pub type P4 = P4Chip<false>;
/// Silicon v3.x.
pub type P4X = P4Chip<true>;
pub type Machine<const V3: bool = false> = esp_soc::Machine<P4Chip<V3>>;

/// A bare P4 with `flash_size` bytes of flash and `psram_size` of PSRAM; the eFuses report v1.0
/// or v3.1 (ESP-IDF's default minimum for v3 builds is `ESP32P4_REV_MIN_301`, and the P4X
/// bootloaders refuse v3.0: their headers say 301..399).
pub fn machine<const V3: bool>(mac: [u8; 6], flash_size: usize, psram_size: usize) -> Machine<V3> {
    let rev = if V3 { (3, 1) } else { (1, 0) };
    let mut m = esp_soc::Machine::new(mac, SocBus::new(flash_size, psram_size, mac, rev));
    m.set_debug(&esp_soc::DebugFlags::from_env());
    m
}

/// The mask ROM's first instruction (`_start`).
pub const RESET_VECTOR: u32 = 0x4FC0_0000;

impl<const V3: bool> Soc for P4Chip<V3> {
    type Core = Cpu;
    type Bus = SocBus;
    const NAME: &'static str = "esp32p4";
    /// The second-stage bootloader sits at 0x2000 (esptool's `BOOTLOADER_FLASH_OFFSET` for the P4).
    const BOOTLOADER_OFFSET: usize = 0x2000;
    /// Silicon before v3 (v0.x, v1.x): `esp32p4_rev0_rom.elf`; v3: `esp32p4_rev300_rom.elf`.
    const ROM_ELF: &'static str = if V3 { "esp32p4_rev300_rom.elf" } else { "esp32p4_rev0_rom.elf" };
    const DEBUG_MODE_REGS: &'static [u32] = &[0x3ff0_6074, 0x3ff0_60f4];
    /// Counted at 360 MHz for both (v3 runs at 400 MHz: a known discrepancy).
    const CPU_HZ: u64 = periph::CPU_HZ;
    const CORES: usize = 2;
    const IDLE_CHUNK: u64 = 64;
    const ROM_DATA_TABLE: &'static [&'static str] = &["_data_table_start"];
    const ROM_DATA_TABLE_END: &'static [&'static str] = &["_data_table_end"];
    const ROM_DATA_TABLE_STRIDE: u32 = 12;
    fn new_core(i: usize) -> Cpu {
        let mut c = Cpu::new_rv32imafc_clic();
        c.hartid = i as u32;
        // the PIE of the core: xespv2p1 before v3, xespv2p2 from v3 (ESP-IDF builds with
        // _xespv2p1 / _xespv2p2 per CONFIG_ESP32P4_SELECTS_REV_LESS_V3, components/soc/project_include.cmake)
        c.pie = Some((if V3 { riscv_rv32::pie::PieVersion::V2p2 } else { riscv_rv32::pie::PieVersion::V2p1 }, Box::default()));
        // before v3 the CLIC is the older draft: mintstatus at CSR 0x346, the threshold in the
        // CLIC's memory-mapped CLIC_INT_THRESH (bits 31:24) rather than the mintthresh CSR
        // (ESP-IDF `soc/esp32p4/include/soc/interrupt_reg.h`, `riscv/csr_clic.h`)
        c.mintstatus_p4v1 = !V3;
        c.reset_pc = RESET_VECTOR;
        c.pc = RESET_VECTOR;
        c
    }
    fn reset_core(c: &mut Cpu, _i: usize) { Cpu::reset(c); }
    fn boot_core(c: &mut Cpu, entry: u32) {
        Cpu::reset(c);
        c.pc = entry;
        c.x[2] = 0x4FF3_C000;                 // a stack the bootloader would have left us
    }
    fn irqs(bus: &SocBus, out: &mut [Option<u32>]) {
        debug_assert_eq!(bus.rev.0 >= 3, V3);
        for (o, p) in out.iter_mut().zip(bus.presented()) { *o = p; }
    }
    /// Core 1 runs the ROM, which waits for its boot address (`LP_SYSTEM_REG_BOOT_ADDR_HP_CORE1`).
    fn core_state(bus: &SocBus, core: usize) -> CoreState {
        if bus.periph.cores_reset || (core == 1 && bus.periph.core1_reset) { return CoreState::Reset; }
        if bus.periph.pmu.asleep || bus.periph.stalled(core) { CoreState::Held } else { CoreState::Running }
    }
}

/// ESP32-P4 TRM v1.0, GPIO_STRAP_REG and chapter 13 (pulls: table 13.2-1). What forcing the download
/// mode writes is not said there: taken from the C6 (bits 3:2 become 01; the ROM says DOWNLOAD to it).
/// The pads that float: GPIO36 reads high (the download mode needs it), the others low, a guess.
pub const STRAPS: esp_soc::straps::Straps = {
    use esp_soc::straps::{strap, Straps};
    Straps { pins: &[strap(0, 38, false), strap(1, 37, false), strap(2, 36, true), strap(3, 35, true), strap(4, 34, false)], boot: 3, forced: Some((0xc, 0x4)) }
};
/// The reset cause of the host's RTS on USB-Serial-JTAG (`USB (UART) reset` in the TRM).
const RST_USB_UART: u32 = 0x17;

impl esp_soc::SocBus for SocBus {
    fn flush_ticks(&mut self) { self.flush_devices(); }
    fn touch_devices(&mut self) { self.dtime.touch(); }
    fn cycles(&self) -> u64 { self.cycles }
    fn cpu_cycles_in(&self, time: u64) -> u64 { self.cpu_clock.cycles_in(time) }
    fn set_world(&mut self, clock: &world::Clock) { self.host_edit();
        self.periph.rng = esp_periph::Rng::from_seed64(clock.stream(0, "soc-rng").next_u64());
    }
    fn next_deadline(&self) -> Option<u64> {
        // the timers as they read once the deferred device time is delivered
        let timer = self.dtime.timer(|| esp_periph::mmio::Dispatch::cycles_until_deadline_after(&self.periph, self.dtime.pending()));
        let board = self.dtime.board(|| self.board.next_deadline()).map(|at| at.saturating_sub(self.cycles).max(1));
        timer.into_iter().chain(board).min()
    }
    fn core_resets(&self) -> u32 { u32::from(self.periph.lp.core1_pulse) << 1 }
    fn core_resets_taken(&mut self) { self.periph.lp.core1_pulse = false; }
    fn core_restarts(&mut self, i: usize) { self.periph.clic[i].reset(); }
    fn irq_dirty(&mut self) -> &mut bool { &mut self.irq_dirty }
    fn refresh_irq(&mut self) -> bool { SocBus::refresh_lines(self); true }
    fn misc(&mut self) -> &mut Misc { &mut self.periph.misc }
    fn load_bytes(&mut self, addr: u32, data: &[u8]) -> Result<(), String> { self.host_edit(); SocBus::load_bytes(self, addr, data) }
    fn write_flash(&mut self, offset: usize, data: &[u8]) -> Result<(), String> { self.host_edit(); SocBus::write_flash(self, offset, data) }
    fn boot_app(&mut self, app_off: usize) -> Result<u32, String> { self.host_edit();
        let image = self.flash.get(app_off..).ok_or("app offset beyond flash")?;
        let img = esp_soc::image::parse(image)?;
        self.periph.lp.wdt.booted();
        for s in &img.segments {
            let start = app_off + s.file_off as usize;
            let end = start + s.len as usize;
            if end > self.flash.len() { return Err("segment beyond flash".into()); }
            if (FLASH_LOW..FLASH_HIGH).contains(&s.load_addr) {
                if (s.load_addr & 0xffff) != (start as u32 & 0xffff) { return Err(format!("segment {:#x} not page-aligned with flash offset {:#x}", s.load_addr, start)); }
                let first = (start as u32) >> 16;
                let pages = ((s.load_addr & 0xffff) + s.len + 0xffff) >> 16;
                for i in 0..pages {
                    let idx = (((s.load_addr - FLASH_LOW) >> 16) + i) as usize;
                    if idx >= MMU_ENTRIES { return Err("segment beyond the flash window".into()); }
                    self.flash_mmu[idx] = FLASH_VALID | (first + i);
                }
                self.mmu_changed();
            } else {
                let data = self.flash[start..end].to_vec();
                SocBus::load_bytes(self, s.load_addr, &data)?;
            }
        }
        Ok(img.entry)
    }
    fn reboot(&mut self, mac: [u8; 6]) -> u32 { self.host_edit();
        let cause = self.periph.lp.reset_cause;
        let old = std::mem::replace(&mut self.periph, periph::Peripherals::new(mac, self.rev));
        let p = &mut self.periph;
        p.efuse = old.efuse;
        p.misc.log_unknown = old.misc.log_unknown;
        // the LP domain (blocks from 0x5011_0000: PMU, LP analog, LP peripherals) keeps its
        // registers through a digital reset, unmodelled ones included
        // (a power-on resets it too)
        if cause != esp_periph::RST_POWERON {
            p.misc.generic = old.misc.generic.into_iter().filter(|&(block, _)| block >= 0x110).collect();
            p.lp = old.lp;
            p.pmu = old.pmu;
            // the PLL and bias settings behind the analog I2C master are analog state: a digital
            // reset leaves them as they were (and the LP clock selection still points at the CPLL)
            p.ana_mst = old.ana_mst;
        }
        p.usb.keep_host(&old.usb, cause == esp_periph::RST_POWERON);
        p.pmu.digital_reset();
        p.rng.continue_from(&old.rng);
        p.lp_adc = old.lp_adc;
        p.lp.sw_reset = false;
        p.lp.wdt = esp32c6::periph::LpSys::new_wdt();        // the watchdog disarmed by the reset
        p.lp.reset_cause = cause;
        p.flash0.0.jedec = old.flash0.0.jedec;
        p.flash1.0.jedec = old.flash1.0.jedec;
        p.gpio.restore_external(&old.gpio);
        // a co-processor's SDIO slave stays wired to its slot: it is another chip, which the
        // reset does not reach (its own enable pin does)
        p.sdmmc.cards = old.sdmmc.cards;
        self.flash_mmu.fill(0);
        self.psram_mmu.fill(0);
        self.mmu_changed();
        self.refresh_cpu_clock();
        self.attach_board_devices();
        self.deliver_pwm();                 // the PWM units are reset: no pin carries a signal
        cause
    }
    fn sw_reset(&self) -> bool { self.periph.lp.sw_reset }
    fn reset_coprocessor(&mut self) -> Result<(), String> { self.host_edit(); self.pulse_coprocessor() }
    fn request_reset(&mut self, cause: u32) { self.host_edit(); self.periph.lp.sw_reset = true; self.periph.lp.reset_cause = cause; }
    fn reset_cause(&self) -> u32 { self.periph.lp.reset_cause }
    fn last_fault(&self) -> Option<(u32, bool)> { self.last_fault }
    fn console_take(&mut self) -> [Vec<u8>; 4] { [std::mem::take(&mut self.periph.usb.tx_out), std::mem::take(&mut self.periph.uart[0].tx_out), std::mem::take(&mut self.periph.uart[1].tx_out), Vec::new()] }
    fn analog_set(&mut self, pin: u8, src: esp_periph::AnalogSource) { self.host_edit(); self.periph.lp_adc.analog.set(pin, src); }
    fn adc_set_raw(&mut self, pin: u8, raw: u16) -> bool { self.host_edit(); periph::LpAdc::is_adc_pin(pin) && self.periph.lp_adc.analog.set_raw(pin, raw) }
    fn adc_observation(&self, pin: u8) -> Option<esp_periph::AdcObservation> {
        periph::LpAdc::is_adc_pin(pin).then(|| self.periph.lp_adc.analog.observation(pin))
    }
    fn serial_input(&mut self, data: &[u8]) { self.host_edit();
        let before = self.periph.usb.irq();
        self.periph.usb.host_input(data);
        self.irq_dirty |= before != self.periph.usb.irq();
    }
    fn uart_input(&mut self, n: usize, data: &[u8]) { self.host_edit();
        let Some(u) = self.periph.uart.get_mut(n) else { return };
        let before = u.irq();
        u.host_input(data);
        self.periph.uart_wakes(n);
        let u = &self.periph.uart[n];
        self.irq_dirty |= before != u.irq();
    }
    fn gpio_release_input(&mut self, pin: u8) { self.host_edit();
        self.irq_dirty |= esp_soc::gpio::release_and_report(&mut self.periph.gpio, &mut self.gpio_events, self.cycles, pin);
    }
    fn gpio_set_input(&mut self, pin: u8, level: bool) { self.host_edit();
        self.irq_dirty |= self.periph.gpio.set_input(pin, level);
        if let Some(ev) = &mut self.gpio_events { ev.push((self.cycles, pin, level)); }
    }
    fn set_flash_size(&mut self, bytes: usize) { self.host_edit();
        self.flash = vec![0xff; bytes];
        self.memory_resized();
        let cap = bytes.trailing_zeros() as u8; self.periph.flash1.0.jedec[2] = cap; self.periph.flash0.0.jedec[2] = cap;
    }
    fn set_psram_size(&mut self, bytes: usize) -> Result<(), String> { self.host_edit();
        self.psram = vec![0; bytes];
        self.memory_resized();
        // PSRAM_CAP [15:13]: 0 none, 1 32 MB, 2 64 MB, 3 16 MB (`EFUSE_PSRAM_CAP`; a guess for the sizes)
        let cap = match bytes >> 20 { 0 => 0, 1..=16 => 3, 17..=32 => 1, _ => 2 };
        let w = self.periph.efuse.read(0x4c);
        self.periph.efuse.write(0x4c, (w & !(7 << 13)) | cap << 13);
        Ok(())
    }
    fn set_strap(&mut self, v: u32) { self.host_edit(); self.periph.gpio.g.latch_straps(v); }
    fn stop_boot_watchdog(&mut self) { self.host_edit(); self.periph.lp.wdt.booted(); }
    fn straps(&self) -> &'static esp_soc::straps::Straps { &STRAPS }
    fn pads(&mut self) -> Option<&mut esp_periph::Gpio> { self.host_edit(); Some(&mut self.periph.gpio.g) }
    fn uart(&mut self, n: usize) -> Option<&mut esp_periph::Uart> { self.host_edit(); self.periph.uart.get_mut(n) }
    fn download_forced(&mut self) -> bool { self.host_edit(); self.periph.usb.download || self.periph.lp.rams[0].read(0x8) >> 2 & 1 != 0 }
    fn usb_lines(&mut self, dtr: bool, rts: bool) { self.host_edit();
        let before = self.periph.usb.irq();
        if self.periph.usb.host_lines(dtr, rts) { esp_soc::SocBus::request_reset(self, RST_USB_UART); }
        self.irq_dirty |= before != self.periph.usb.irq();
    }
    fn set_reset_cause(&mut self, c: u32) { self.host_edit(); self.periph.lp.reset_cause = c; }
    fn set_debug(&mut self, f: &esp_soc::DebugFlags) {
        self.debug = f.clone();
        for area in f.iter() { esp_periph::Dispatch::debug(&mut self.periph, area, true); }
        self.periph.misc.log_all = f.has("mmio");
        if f.has("pcs") { self.pc_hist = Some(Default::default()); }
    }
    fn observe_gpio(&mut self, on: bool) { self.gpio_events = if on { Some(Vec::new()) } else { None }; }
    fn take_gpio_events(&mut self) -> Vec<(u64, u8, bool)> { self.gpio_events.as_mut().map(std::mem::take).unwrap_or_default() }
    fn gpio_input(&self) -> u64 { self.periph.gpio.input }
    fn pwm_output(&self, pin: u8) -> Option<(f64, u32)> { self.periph.pwm_output(pin) }
    fn board(&mut self) -> &mut dyn BoardModel { self.host_edit(); &mut *self.board }
    fn board_ref(&self) -> &dyn BoardModel { &*self.board }
    fn take_audio(&mut self) -> Option<(Vec<i16>, u32, u8)> {
        let i2s = esp_periph::i2s::take_host_audio(&mut self.periph.i2s);
        self.pwm.speaker.host_audio(self.cycles, i2s, &mut *self.board)
    }
    fn flash_image(&self) -> &[u8] { &self.flash }
    fn irq_sources_of(&self, core: usize, line: u32) -> Vec<usize> { (0..src::COUNT).filter(|&s| self.periph.intmtx.map[core & 1][s] == line).collect() }
    fn report(&self) -> String { [self.board.report(), self.pwm.speaker.report().unwrap_or_default(), self.coproc.as_ref().map_or(String::new(), |(cp, _)| cp.summary()), self.pc_report()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join("\n") }
}
