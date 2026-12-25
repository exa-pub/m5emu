//! The ESP32-S31 as a `Soc`: two RV32IMAFC cores, each with a CLIC, on `bus::SocBus`.
use crate::bus::{SocBus, FLASH_HIGH, FLASH_LOW, FLASH_VALID, MMU_ENTRIES};
use crate::periph::{self, src};
use esp_periph::Misc;
use esp_soc::{BoardModel, CoreState, Soc};
use riscv_rv32::Cpu;

#[derive(emu_snap::Snap)]
pub struct S31;
pub type Machine = esp_soc::Machine<S31>;

/// A bare S31 with `flash_size` bytes of flash and `psram_size` of PSRAM; the eFuses report v0.0.
pub fn machine(mac: [u8; 6], flash_size: usize, psram_size: usize) -> Machine {
    let mut m = esp_soc::Machine::new(mac, SocBus::new(flash_size, psram_size, mac));
    m.set_debug(&esp_soc::DebugFlags::from_env());
    m
}

/// The mask ROM's first instruction (`_start`, the ELF's entry).
pub const RESET_VECTOR: u32 = 0x2F80_0000;

impl Soc for S31 {
    type Core = Cpu;
    type Bus = SocBus;
    const NAME: &'static str = "esp32s31";
    /// The second-stage bootloader sits at 0x2000, as on the P4 (the xiaozhi images have it there).
    const BOOTLOADER_OFFSET: usize = 0x2000;
    const ROM_ELF: &'static str = "esp32s31_rev0_rom.elf";
    const DEBUG_MODE_REGS: &'static [u32] = &[0x2d00_2064, 0x2d00_20ec];
    const CPU_HZ: u64 = periph::CPU_HZ;
    const CORES: usize = 2;
    const IDLE_CHUNK: u64 = 64;
    const ROM_DATA_TABLE: &'static [&'static str] = &["_data_table_start"];
    const ROM_DATA_TABLE_END: &'static [&'static str] = &["_data_table_end"];
    const ROM_DATA_TABLE_STRIDE: u32 = 12;
    fn new_core(i: usize) -> Cpu {
        let mut c = Cpu::new_rv32imafc_clic();
        c.hartid = i as u32;
        // the PIE of the P4 v3 (`lib.rs`) and the hardware loops, both enabled lazily by FreeRTOS
        // through the `EXT_ILL` CSR; only core 1 has a PIE, on core 0 its instructions are illegal
        // without a reason (`_panic_handler`, components/riscv/vectors.S of ESP-IDF v6.1)
        if i == 1 { c.pie = Some((riscv_rv32::pie::PieVersion::V2p2, Box::default())); }
        c.ext_ill_csr = true;
        c.reset_pc = RESET_VECTOR;
        c.pc = RESET_VECTOR;
        c
    }
    fn reset_core(c: &mut Cpu, _i: usize) { Cpu::reset(c); }
    fn boot_core(c: &mut Cpu, entry: u32) {
        Cpu::reset(c);
        c.pc = entry;
        c.x[2] = 0x2F07_0000;                 // a stack the bootloader would have left us
    }
    fn irqs(bus: &SocBus, out: &mut [Option<u32>]) {
        for (core, o) in out.iter_mut().enumerate().take(2) { *o = bus.periph.clic[core].pending(); }
    }
    /// Core 1 is held in reset with its clock off until the app releases it through
    /// `HP_SYS_CLKRST_HPCORE1_CTRL0`; then it runs the ROM, which jumps to its boot address
    /// (`LP_SYSTEM_REG_BOOT_ADDR_HP_CORE1`, bit 31 set).
    fn core_state(bus: &SocBus, core: usize) -> CoreState {
        if bus.periph.pmu.asleep || bus.periph.stalled(core) { return CoreState::Held; }
        if core == 0 { return if bus.periph.core0_reset { CoreState::Reset } else { CoreState::Running }; }
        let (clk, reset) = bus.periph.clkrst.core1();
        if reset { CoreState::Reset } else if clk { CoreState::Running } else { CoreState::Held }
    }
}

/// GPIO61 low and GPIO60 high start the download mode (esptool's documentation for the ESP32-S31,
/// https://docs.espressif.com/projects/esptool/en/latest/esp32s31/advanced-topics/boot-mode-selection.html);
/// their bits are what the mask ROM tests. The other straps are not modelled. What forcing the
/// download mode writes is a guess after the C5 (the ROM says DOWNLOAD to it); FORCE_DOWNLOAD_BOOT
/// is bit 2 of LP_SYSTEM_REG_SYS_CTRL
/// (https://github.com/espressif/esp-idf/blob/be3962c13405c525d8c5c5875ab1c0ef4b37b984/components/soc/esp32s31/register/soc/lp_system_reg.h#L62-L68).
pub const STRAPS: esp_soc::straps::Straps = {
    use esp_soc::straps::{strap, Straps};
    Straps { pins: &[strap(3, 60, true), strap(4, 61, true)], boot: 4, forced: Some((0x18, 0x8)) }
};
/// The reset cause of the host's RTS on USB-Serial-JTAG (`USB (UART) reset`, soc/reset_reasons.h there).
const RST_USB_UART: u32 = 0x17;

impl esp_soc::SocBus for SocBus {
    fn flush_ticks(&mut self) { self.flush_devices(); }
    fn touch_devices(&mut self) { self.dtime.touch(); }
    fn world_command(&mut self, cmd: &str) -> Result<String, String> { self.host_edit();
        let now_us = esp_soc::SocBus::cycles(self) / (periph::CPU_HZ / 1_000_000);
        self.periph.wifi_mac.mac.air.command(cmd, now_us)
    }
    fn set_world(&mut self, clock: &world::Clock) { self.host_edit();
        self.periph.rng = esp_periph::Rng::from_seed64(clock.stream(0, "soc-rng").next_u64());
        self.periph.wifi_mac.mac.air.set_clock(*clock);
    }
    fn attach_wifi(&mut self, cfg: world::wifi::ApConfig, nat: Option<world::net::nat::Nat>) -> Result<(), String> { self.host_edit();
        self.periph.wifi_mac.mac.air.attach_new(cfg, nat, self.debug.has("wifi-frames"), self.debug.has("net"), self.debug.has("air"));
        Ok(())
    }
    fn set_ethernet_relay(&mut self, enabled: bool) -> Result<(), String> { self.host_edit(); self.periph.wifi_mac.mac.air.set_relay(enabled); Ok(()) }
    fn take_ethernet_frames(&mut self) -> Vec<Vec<u8>> { self.host_edit(); self.periph.wifi_mac.mac.air.take_relay_frames() }
    fn receive_ethernet_frame(&mut self, frame: &[u8]) -> Result<(), String> { self.host_edit(); self.periph.wifi_mac.mac.air.receive_relay_frame(frame) }
    fn wifi_state(&self) -> String { self.periph.wifi_mac.mac.air.host_state() }
    fn cycles(&self) -> u64 { self.cycles }
    fn cpu_cycles_in(&self, time: u64) -> u64 { self.cpu_clock.cycles_in(time) }
    fn next_deadline(&self) -> Option<u64> {
        // the timers as they read once the deferred device time is delivered
        let timer = self.dtime.timer(|| esp_periph::mmio::Dispatch::cycles_until_deadline_after(&self.periph, self.dtime.pending()));
        let board = self.dtime.board(|| self.board.next_deadline()).map(|at| at.saturating_sub(self.cycles).max(1));
        // LCD_CAM's panel taking pixels: its DMA's EOF interrupts are what refill a bounce buffer
        let lcd = self.periph.lcd_deadline(self.dtime.pending()).map(|c| c.max(1));
        timer.into_iter().chain(board).chain(lcd).min()
    }
    fn core_resets(&self) -> u32 { u32::from(self.periph.lp.core1_pulse) << 1 }
    fn core_resets_taken(&mut self) { self.periph.lp.core1_pulse = false; }
    fn core_restarts(&mut self, i: usize) { self.periph.clic[i].reset(); }
    fn irq_dirty(&mut self) -> &mut bool { &mut self.irq_dirty }
    fn refresh_irq(&mut self) -> bool { self.periph.refresh_lines(); true }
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
        let old = std::mem::replace(&mut self.periph, periph::Peripherals::new(mac));
        let p = &mut self.periph;
        p.efuse = old.efuse;
        p.misc.log_unknown = old.misc.log_unknown;
        // the LP domain (blocks from 0x2070_0000) keeps its registers through a digital reset, not
        // through a power-on
        if cause != esp_periph::RST_POWERON {
            p.misc.generic = old.misc.generic.into_iter().filter(|&(block, _)| block >= 0x700).collect();
            p.lp = old.lp;
            p.pmu = old.pmu;
            p.ana_mst = old.ana_mst;
        }
        p.usb.keep_host(&old.usb, cause == esp_periph::RST_POWERON);
        p.pmu.digital_reset();
        p.rng.continue_from(&old.rng);
        p.wifi_mac.mac.air = old.wifi_mac.mac.air.surviving_reboot(); p.wifi_mac.mac.log = old.wifi_mac.mac.log;
        p.lp.sw_reset = false;
        p.lp.wdt = esp32c6::periph::LpSys::new_wdt();        // the watchdog disarmed by the reset
        p.lp.reset_cause = cause;
        p.flash0.0.jedec = old.flash0.0.jedec;
        p.flash1.0.jedec = old.flash1.0.jedec;
        p.gpio_s31.g.restore_external(&old.gpio_s31.g);
        self.flash_mmu.fill(0);
        self.psram_mmu.fill(0);
        self.flash_mmu_ctrl = crate::bus::FLASH_MMU_CTRL_RESET;
        self.psram_mmu_ctrl = 0;
        self.mmu_changed();
        self.refresh_cpu_clock();
        self.attach_board_devices();
        self.deliver_pwm();                 // the PWM units are reset: no pin carries a signal
        cause
    }
    fn sw_reset(&self) -> bool { self.periph.lp.sw_reset }
    fn request_reset(&mut self, cause: u32) { self.host_edit(); self.periph.lp.sw_reset = true; self.periph.lp.reset_cause = cause; }
    fn reset_cause(&self) -> u32 { self.periph.lp.reset_cause }
    fn last_fault(&self) -> Option<(u32, bool)> { self.last_fault }
    fn console_take(&mut self) -> [Vec<u8>; 4] { [std::mem::take(&mut self.periph.usb.tx_out), std::mem::take(&mut self.periph.uart[0].tx_out), std::mem::take(&mut self.periph.uart[1].tx_out), Vec::new()] }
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
        self.irq_dirty |= esp_soc::gpio::release_and_report(&mut self.periph.gpio_s31.g, &mut self.gpio_events, self.cycles, pin);
    }
    fn gpio_set_input(&mut self, pin: u8, level: bool) { self.host_edit();
        self.irq_dirty |= self.periph.gpio_s31.g.set_input(pin, level);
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
        Ok(())
    }
    fn set_strap(&mut self, v: u32) { self.host_edit(); self.periph.gpio_s31.g.latch_straps(v); }
    fn stop_boot_watchdog(&mut self) { self.host_edit(); self.periph.lp.wdt.booted(); }
    fn straps(&self) -> &'static esp_soc::straps::Straps { &STRAPS }
    fn pads(&mut self) -> Option<&mut esp_periph::Gpio> { self.host_edit(); Some(&mut self.periph.gpio_s31.g) }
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
    fn gpio_input(&self) -> u64 { self.periph.gpio_s31.g.input }
    fn pwm_output(&self, pin: u8) -> Option<(f64, u32)> { self.periph.pwm_output(pin) }
    fn board(&mut self) -> &mut dyn BoardModel { self.host_edit(); &mut *self.board }
    fn board_ref(&self) -> &dyn BoardModel { &*self.board }
    fn take_audio(&mut self) -> Option<(Vec<i16>, u32, u8)> {
        let i2s = esp_periph::i2s::take_host_audio(self.periph.i2s.iter_mut().map(|p| &mut p.i2s));
        self.pwm.speaker.host_audio(self.cycles, i2s, &mut *self.board)
    }
    fn flash_image(&self) -> &[u8] { &self.flash }
    fn irq_sources_of(&self, core: usize, line: u32) -> Vec<usize> { (0..src::COUNT).filter(|&s| self.periph.intmtx.map[core & 1][s] == line).collect() }
    fn report(&self) -> String { [self.board.report(), self.pwm.speaker.report().unwrap_or_default(), self.periph.wifi_mac.mac.air.report(), self.pc_report()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join("\n") }
}

#[cfg(test)]
mod tests {
    use super::*;
    use riscv_rv32::pie::PieVersion;
    #[test]
    fn only_core_1_has_the_pie_its_firmware_is_built_for() {
        assert!(<S31 as Soc>::new_core(0).pie.is_none());
        assert_eq!(<S31 as Soc>::new_core(1).pie.map(|p| p.0), Some(PieVersion::V2p2));
    }
}
