//! The ESP32-C3 as a `Soc`: one RV32IMC core on `bus::SocBus`, a bare module (no board).
use crate::bus::{SocBus, DBUS_HIGH, DBUS_LOW, IBUS_HIGH, IBUS_LOW, MMU_ENTRIES, MMU_INVALID};
use crate::periph::{self, src};
use esp_periph::Misc;
use esp_soc::{BoardModel, CoreState, Soc};
use riscv_rv32::Cpu;

#[derive(emu_snap::Snap)]
pub struct C3;
pub type Machine = esp_soc::Machine<C3>;

pub fn machine(mac: [u8; 6], flash_size: usize) -> Machine { let mut m = Machine::new(mac, SocBus::new(flash_size, mac)); m.set_debug(&esp_soc::DebugFlags::from_env()); m }

impl Soc for C3 {
    type Core = Cpu;
    type Bus = SocBus;
    const NAME: &'static str = "esp32c3";
    const ROM_ELF: &'static str = "esp32c3_rev3_rom.elf";
    const DEBUG_MODE_REGS: &'static [u32] = &[0x600c_e098];
    const CPU_HZ: u64 = periph::CPU_HZ;
    const CORES: usize = 1;
    fn core_state(bus: &SocBus, _core: usize) -> CoreState { if bus.periph.sleep.asleep { CoreState::Held } else { CoreState::Running } }
    const IDLE_CHUNK: u64 = 64;
    const ROM_DATA_TABLE: &'static [&'static str] = &["_data_end_btdm_rom", "_data_start"];
    // The BT controller's ROM data: ROM's `btdm_controller_rom_data_init` (0x40002c96) copies 12
    // bytes to 0x3fcdf09c from where the word `_data_start_btdm_rom` (0x400591fc) points,
    // 0x4005966c, past what the ROM ELF holds, so the image (`.data_btdm`) goes there: the MISC
    // task's handler table, without which ACL buffers freed in the link controller's interrupt
    // are never freed (as on the S3).
    const ROM_DATA_IMAGES: &'static [(&'static str, u32)] = &[(".data_btdm", 0x4005_91fc)];
    fn new_core(_i: usize) -> Cpu { Cpu::new() }
    fn function_hooks(bus: &SocBus) -> &[u32] { &bus.ble.hooks }
    fn function_hook(core: &mut Cpu, bus: &mut SocBus) -> bool { crate::ble::intercept(core, bus) }
    fn reset_core(c: &mut Cpu, _i: usize) { Cpu::reset(c); }
    fn boot_core(c: &mut Cpu, entry: u32) {
        Cpu::reset(c);
        c.pc = entry;
        c.x[2] = 0x3FCD_E000;                 // a stack the bootloader would have left us
    }
    fn irqs(bus: &SocBus, out: &mut [Option<u32>]) { out[0] = bus.presented()[0]; }
}

/// ESP32-C3 TRM v1.4, GPIO_STRAP_REG and chapter 7 (pulls: table 7.1-1; forced: 7.2, bits 3:2 become
/// 01). GPIO2 and GPIO8 float: read high, a guess (the download mode needs GPIO8 high).
pub const STRAPS: esp_soc::straps::Straps = {
    use esp_soc::straps::{strap, Straps};
    Straps { pins: &[strap(0, 2, true), strap(2, 8, true), strap(3, 9, true)], boot: 3, forced: Some((0xc, 0x4)) }
};
/// The reset cause of the host's RTS on USB-Serial-JTAG (`USB (UART) reset` in the TRM).
const RST_USB_UART: u32 = 0x15;

impl esp_soc::SocBus for SocBus {
    fn flush_ticks(&mut self) { self.flush_devices(); }
    fn touch_devices(&mut self) { self.dtime.touch(); }
    fn enable_ble(&mut self, elf: &esp_soc::elf::Elf) -> Result<(), String> { self.host_edit();
        if self.periph.ble_lc.enabled() { return Err("HCI BLE and full BLE are mutually exclusive".into()) }
        self.ble.enable(&elf.by_name, elf.symbol_sizes.get("esp_bt_controller_init").copied().unwrap_or(0), &<Self as esp_soc::ble::vhci::VhciBus>::abi()) }
    fn enable_ble_full(&mut self, observe: bool) -> Result<(), String> { self.host_edit();
        if !self.ble.hooks.is_empty() { return Err("HCI BLE and full BLE are mutually exclusive".into()) }
        self.periph.enable_ble_full(observe);
        Ok(())
    }
    // without `--ble` the commands go to the world's central, which connects to the chip's own
    // controller on the air
    fn ble_enabled(&self) -> bool { true }
    fn ble_pending_commands(&self) -> usize { self.ble.pending_commands() }
    fn ble_command(&mut self, command: &str) -> Result<(), String> { self.host_edit(); self.ble.command(command, self.cycles, periph::CPU_HZ) }
    fn world_command(&mut self, cmd: &str) -> Result<String, String> { self.host_edit();
        self.flush_ticks();
        let now_us = esp_soc::SocBus::cycles(self) / (crate::periph::CPU_HZ / 1_000_000);
        let r = self.periph.wifi.air.command(cmd, now_us);

        r
    }
    fn set_world(&mut self, clock: &world::Clock) { self.host_edit();
        self.flush_ticks();
        let seed = clock.stream(0, "soc-rng").next_u64();
        self.periph.rng = esp_periph::Rng::from_seed64(seed);
        self.periph.wifi.air.set_clock(*clock);
    }
    fn attach_wifi(&mut self, cfg: world::wifi::ApConfig, nat: Option<world::net::nat::Nat>) -> Result<(), String> { self.host_edit();
        self.periph.wifi.air.attach_new(cfg, nat, self.debug.has("wifi-frames"), self.debug.has("net"), self.debug.has("air"));
        self.periph.refresh_work();
        Ok(())
    }
    fn set_ethernet_relay(&mut self, enabled: bool) -> Result<(), String> { self.host_edit();
        self.periph.wifi.air.set_relay(enabled);
        self.periph.refresh_work();
        Ok(())
    }
    fn take_ethernet_frames(&mut self) -> Vec<Vec<u8>> { self.host_edit();
        self.periph.wifi.air.take_relay_frames()
    }
    fn receive_ethernet_frame(&mut self, frame: &[u8]) -> Result<(), String> { self.host_edit();
        self.periph.wifi.air.receive_relay_frame(frame)
    }
    fn cycles(&self) -> u64 { self.cycles }
    fn cpu_cycles_in(&self, time: u64) -> u64 { self.cpu_clock.cycles_in(time) }
    fn report(&self) -> String {
        let i2s = &self.periph.i2s;
        let i2s = if i2s.frames_out + i2s.frames_in > 0 { format!("[emu] i2s: {} frames out at {} Hz, {} frames in", i2s.frames_out, i2s.sample_rate, i2s.frames_in) } else { String::new() };
        [i2s, self.board.report(), self.pwm.speaker.report().unwrap_or_default(), self.periph.wifi.air.report()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join("\n")
    }
    fn next_deadline(&self) -> Option<u64> {
        if self.pins_active { return self.pin_deadline(); }
        // the timers as they read once the deferred device time is delivered
        self.timer_deadline()
    }
    fn irq_dirty(&mut self) -> &mut bool { &mut self.irq_dirty }
    fn refresh_irq(&mut self) -> bool { SocBus::refresh_lines(self); true }
    fn misc(&mut self) -> &mut Misc { &mut self.periph.misc }
    fn load_bytes(&mut self, addr: u32, data: &[u8]) -> Result<(), String> { self.host_edit(); SocBus::load_bytes(self, addr, data) }
    fn write_flash(&mut self, offset: usize, data: &[u8]) -> Result<(), String> { self.host_edit(); SocBus::write_flash(self, offset, data) }
    /// Copy the RAM segments, map the flash-resident ones through the MMU, as the 2nd-stage bootloader would.
    fn boot_app(&mut self, app_off: usize) -> Result<u32, String> { self.host_edit();
        let image = self.flash.get(app_off..).ok_or("app offset beyond flash")?;
        let img = esp_soc::image::parse(image)?;
        self.periph.rtc.wdt.booted();
        self.periph.system.preset_after_bootloader();
        self.periph.rtc.preset_after_bootloader();
        for s in &img.segments {
            let start = app_off + s.file_off as usize;
            let end = start + s.len as usize;
            if end > self.flash.len() { return Err("segment beyond flash".into()); }
            let mapped = (DBUS_LOW..DBUS_HIGH).contains(&s.load_addr) || (IBUS_LOW..IBUS_HIGH).contains(&s.load_addr);
            if mapped {
                // The C3 has ONE 128-entry table for both buses, and software keeps the DROM and
                // IROM page ranges disjoint (`CACHE_DROM_MMU_START = CACHE_IROM_MMU_END`). Naively
                // indexing by `vaddr & 0x7FFFFF` makes 0x3C01_0000 and 0x4201_0000 collide, so a
                // direct app boot needs the bootloader's split, which we do not model yet.
                if (DBUS_LOW..DBUS_HIGH).contains(&s.load_addr) {
                    return Err("--boot app is not supported on the C3 yet: its DROM and IROM share \
                                one MMU table and need the bootloader's page split. Boot from the \
                                mask ROM instead (--boot rom with --bootloader/--ptable/--app)".into());
                }
                if (s.load_addr & 0xffff) != (start as u32 & 0xffff) {
                    return Err(format!("segment {:#x} not page-aligned with flash offset {:#x}", s.load_addr, start));
                }
                let first_page = (start as u32) >> 16;
                if !s.load_addr.checked_add(s.len).is_some_and(|end| end <= IBUS_HIGH) {
                    return Err("segment beyond the flash window".into());
                }
                let npages = ((s.load_addr & 0xffff) + s.len + 0xffff) >> 16;
                let first_entry = ((s.load_addr & 0x7F_FFFF) >> 16) as usize;
                for i in 0..npages {
                    self.mmu[first_entry + i as usize] = first_page + i;
                }
                self.mmu_changed();
            } else {
                let data = self.flash[start..end].to_vec();
                SocBus::load_bytes(self, s.load_addr, &data)?;
            }
        }
        Ok(img.entry)
    }
    /// Digital peripherals re-created, SRAM kept.
    fn reboot(&mut self, mac: [u8; 6]) -> u32 { self.host_edit();
        if let Some((off, original)) = self.ble.original_flash.take() { self.flash[off..off + original.len()].copy_from_slice(&original); self.flash_written(off, original.len()); }
        self.ble.reset();
        let cause = self.periph.rtc.reset_cause;
        let mut old = std::mem::replace(&mut self.periph, periph::Peripherals::new(mac));
        let p = &mut self.periph;
        p.wifi.air = old.wifi.air.surviving_reboot();
        p.rng.continue_from(&old.rng); p.wifi.log = old.wifi.log;
        if old.ble_lc.enabled() {
            p.enable_ble_full(old.ble_lc.observing());
            p.ble_lc.keep_observations(&mut old.ble_lc);
        }
        p.refresh_work();
        p.efuse = old.efuse;
        p.adc.analog = old.adc.analog;
        p.misc.log_unknown = old.misc.log_unknown;
        p.usb.keep_host(&old.usb, cause == esp_periph::RST_POWERON);
        // the RTC domain keeps its registers and its timer over a reset of the digital core; the
        // watchdog is the new one, disarmed
        if cause != esp_periph::RST_POWERON { p.rtc.ram = old.rtc.ram; p.rtc.slow_ticks = old.rtc.slow_ticks; }
        p.rtc.reset_cause = cause;
        // The flash chip is on the board, not in the chip: its JEDEC capacity survives a reset.
        // (Real silicon reported 4 MB on every boot; without this the emulator re-detected the
        // default 8 MB from the second boot onward.)
        p.spi0.jedec = old.spi0.jedec;
        p.spi1.jedec = old.spi1.jedec;
        p.gpio.restore_external(&old.gpio);
        // Publish the cause where the ROM reads it, so the boot banner says RTC_SW_CPU_RST like
        // real silicon rather than POWERON.
        p.rtc.ram.write(0x38, cause | (cause << 6));
        self.mmu = [MMU_INVALID; MMU_ENTRIES];
        self.mmu_changed();
        self.refresh_cpu_clock();
        self.attach_board_devices();
        self.deliver_pwm();                 // the PWM units are reset: no pin carries a signal
        cause
    }
    fn sw_reset(&self) -> bool { self.periph.rtc.sw_reset }
    fn request_reset(&mut self, cause: u32) { self.host_edit(); self.periph.rtc.sw_reset = true; self.periph.rtc.reset_cause = cause; }
    fn reset_cause(&self) -> u32 { self.periph.rtc.reset_cause }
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
        self.irq_dirty |= before != u.irq();
        self.periph.sleep.uart_input |= 1 << n;
    }
    fn analog_set(&mut self, pin: u8, src: esp_periph::AnalogSource) { self.host_edit(); self.periph.adc.analog.set(pin, src); }
    fn adc_set_raw(&mut self, pin: u8, raw: u16) -> bool { self.host_edit(); pin <= 5 && self.periph.adc.analog.set_raw(pin, raw) }
    fn adc_observation(&self, pin: u8) -> Option<esp_periph::AdcObservation> {
        (pin <= 5).then(|| self.periph.adc.analog.observation(pin))
    }
    fn gpio_release_input(&mut self, pin: u8) { self.host_edit();
        self.irq_dirty |= esp_soc::gpio::release_and_report(&mut self.periph.gpio, &mut self.gpio_events, self.cycles, pin);
    }
    fn gpio_set_input(&mut self, pin: u8, level: bool) { self.host_edit();
        self.irq_dirty |= self.periph.gpio.set_input(pin, level);
        self.periph.gpio.input_changes.clear();
        if let Some(ev) = &mut self.gpio_events { ev.push((self.cycles, pin, level)); }
    }
    fn set_flash_size(&mut self, bytes: usize) { self.host_edit();
        self.flash = vec![0xff; bytes];
        self.memory_resized();
        let cap = bytes.trailing_zeros() as u8; self.periph.spi1.jedec[2] = cap; self.periph.spi0.jedec[2] = cap;
    }
    fn set_strap(&mut self, v: u32) { self.host_edit(); self.periph.gpio.latch_straps(v); }
    fn stop_boot_watchdog(&mut self) { self.host_edit(); self.periph.rtc.wdt.booted(); }
    fn straps(&self) -> &'static esp_soc::straps::Straps { &STRAPS }
    fn pads(&mut self) -> Option<&mut esp_periph::Gpio> { self.host_edit(); Some(&mut self.periph.gpio) }
    fn uart(&mut self, n: usize) -> Option<&mut esp_periph::Uart> { self.host_edit(); self.periph.uart.get_mut(n) }
    fn download_forced(&mut self) -> bool { self.host_edit(); self.periph.usb.download || self.periph.rtc.ram.read(0xf4) & 1 != 0 }
    fn usb_lines(&mut self, dtr: bool, rts: bool) { self.host_edit();
        let before = self.periph.usb.irq();
        if self.periph.usb.host_lines(dtr, rts) { esp_soc::SocBus::request_reset(self, RST_USB_UART); }
        self.irq_dirty |= before != self.periph.usb.irq();
    }
    fn set_reset_cause(&mut self, c: u32) { self.host_edit(); self.periph.rtc.ram.write(0x38, c | (c << 6)); self.periph.rtc.reset_cause = c; }
    fn set_debug(&mut self, f: &esp_soc::DebugFlags) {
        self.debug = f.clone();
        for area in f.iter() { esp_periph::Dispatch::debug(&mut self.periph, area, true); }
        self.periph.misc.log_all = f.has("mmio");
    }
    fn observe_gpio(&mut self, on: bool) { self.gpio_events = if on { Some(Vec::new()) } else { None }; }
    fn take_gpio_events(&mut self) -> Vec<(u64, u8, bool)> { self.gpio_events.as_mut().map(std::mem::take).unwrap_or_default() }
    fn gpio_input(&self) -> u64 { self.periph.gpio.input }
    fn gpio_state(&self, pin: u8) -> Option<esp_soc::GpioState> {
        if pin > 21 { return None; }
        let mux = self.periph.io_mux.read(4 + u32::from(pin) * 4);
        Some(esp_soc::GpioState::new(
            self.periph.gpio.out & (1u64 << pin) != 0,
            self.periph.gpio.enable & (1u64 << pin) != 0,
            mux & (1 << 8) != 0,
            mux & (1 << 7) != 0,
        ))
    }
    fn pwm_output(&self, pin: u8) -> Option<(f64, u32)> { self.periph.ledc.output(&self.periph.gpio, pin) }

    fn board(&mut self) -> &mut dyn BoardModel { self.host_edit(); &mut *self.board }
    fn board_ref(&self) -> &dyn BoardModel { &*self.board }
    fn take_audio(&mut self) -> Option<(Vec<i16>, u32, u8)> {
        let i2s = esp_periph::i2s::take_host_audio([&mut self.periph.i2s]);
        self.pwm.speaker.host_audio(self.cycles, i2s, &mut *self.board)
    }
    fn flash_image(&self) -> &[u8] { &self.flash }
    fn wifi_state(&self) -> String { self.periph.wifi.air.host_state() }
    fn irq_sources_of(&self, _core: usize, line: u32) -> Vec<usize> { (0..src::COUNT).filter(|&s| self.periph.intc.map[s] == line).collect() }
}

impl SocBus {
    #[inline(never)]
    /// `cycles_until_timer` once the deferred device time is delivered.
    fn timer_deadline(&self) -> Option<u64> { self.dtime.timer(|| esp_periph::mmio::Dispatch::cycles_until_deadline_after(&self.periph, self.dtime.pending())) }
    fn pin_deadline(&self) -> Option<u64> {
        let timer = self.timer_deadline();
        let timer = if self.periph.rmt.rmt.is_running() { Some(timer.unwrap_or(u64::MAX).min(31)) } else { timer };
        if !self.board_edges { return timer; }
        let board = self.dtime.board(|| self.board.next_deadline()).map(|t| t.saturating_sub(self.cycles).max(1));
        match (timer, board) { (Some(a), Some(b)) => Some(a.min(b)), (a, b) => a.or(b) }
    }
}
