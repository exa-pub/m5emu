//! The ESP32-C6 as a `Soc`: one RV32IMAC core on `bus::SocBus`, a bare module (no board yet).
use crate::bus::{SocBus, FLASH_HIGH, FLASH_LOW, MMU_ENTRIES, MMU_VALID};
use crate::periph::{self, src};
use esp_periph::Misc;
use esp_soc::{BoardModel, Soc, CoreState};
use riscv_rv32::Cpu;

#[derive(emu_snap::Snap)]
pub struct C6;
pub type Machine = esp_soc::Machine<C6>;

pub fn machine(mac: [u8; 6], flash_size: usize) -> Machine { let mut m = Machine::new(mac, SocBus::new(flash_size, mac)); m.set_debug(&esp_soc::DebugFlags::from_env()); m }

impl Soc for C6 {
    type Core = Cpu;
    type Bus = SocBus;
    const NAME: &'static str = "esp32c6";
    const ROM_ELF: &'static str = "esp32c6_rev0_rom.elf";
    const DEBUG_MODE_REGS: &'static [u32] = &[0x600c_2074];
    const CPU_HZ: u64 = periph::CPU_HZ;
    const CORES: usize = 1;
    fn core_state(bus: &SocBus, _core: usize) -> CoreState { if bus.periph.pmu.asleep { CoreState::Held } else { CoreState::Running } }
    const IDLE_CHUNK: u64 = 64;
    /// the C6 ROM's initialiser table: 12-byte (dst_start, dst_end, rom_src) entries
    const ROM_DATA_TABLE: &'static [&'static str] = &["_data_table_start"];
    const ROM_DATA_TABLE_END: &'static [&'static str] = &["_data_table_end"];
    const ROM_DATA_TABLE_STRIDE: u32 = 12;
    fn new_core(_i: usize) -> Cpu { Cpu::new_rv32imac() }
    fn function_hooks(bus: &SocBus) -> &[u32] { &bus.ble.hooks }
    fn function_hook(core: &mut Cpu, bus: &mut SocBus) -> bool { crate::ble::intercept(core, bus) }
    fn reset_core(c: &mut Cpu, _i: usize) { Cpu::reset(c); }
    fn boot_core(c: &mut Cpu, entry: u32) {
        Cpu::reset(c);
        c.pc = entry;
        c.x[2] = 0x4087_E000;                 // a stack the bootloader would have left us
    }
    fn irqs(bus: &SocBus, out: &mut [Option<u32>]) { out[0] = bus.presented()[0]; }
}

/// ESP32-C6 TRM v1.2, GPIO_STRAP_REG and chapter 9 (pulls: table 9.2-1; forced: 9.2.2, bits 3:2 become
/// 01). The pads that float: GPIO8 reads high (the download mode needs it), the others low, a guess.
pub const STRAPS: esp_soc::straps::Straps = {
    use esp_soc::straps::{strap, Straps};
    Straps { pins: &[strap(2, 8, true), strap(3, 9, true), strap(4, 15, false), strap(5, 4, false), strap(6, 5, false)], boot: 3, forced: Some((0xc, 0x4)) }
};
/// The reset cause of the host's RTS on USB-Serial-JTAG (`USB (UART) reset` in the TRM).
const RST_USB_UART: u32 = 0x15;

impl esp_soc::SocBus for SocBus {
    fn flush_ticks(&mut self) { self.flush_devices(); }
    fn touch_devices(&mut self) { self.dtime.touch(); }
    fn hold_in_reset(&mut self, held: bool) { self.periph.sdio.link.lock().unwrap().in_reset = held; }
    fn enable_ble(&mut self, elf: &esp_soc::elf::Elf) -> Result<(), String> { self.host_edit(); self.ble.enable(&elf.by_name, elf.symbol_sizes.get("esp_bt_controller_init").copied().unwrap_or(0), elf.idf_version().unwrap_or(""), crate::bus::FLASH_LOW..crate::bus::FLASH_HIGH) }
    // without `--ble` the commands go to the world's central, which connects to the chip's own
    // controller on the air
    fn ble_enabled(&self) -> bool { true }
    fn ble_pending_commands(&self) -> usize { if self.ble.hooks.is_empty() { self.air_host.pending_commands() } else { self.ble.session.pending_commands() } }
    fn ble_command(&mut self, command: &str) -> Result<(), String> { self.host_edit();
        if !self.ble.hooks.is_empty() { return self.ble.command(command, self.cycles, periph::CPU_HZ) }
        let result = self.air_host.command(command);
        self.air_host_step();
        result
    }
    fn world_command(&mut self, cmd: &str) -> Result<String, String> { self.host_edit();
        self.flush_ticks();
        let now_us = esp_soc::SocBus::cycles(self) / (crate::periph::CPU_HZ / 1_000_000);
        let r = self.periph.wifi_mac.air.command(cmd, now_us);

        r
    }
    fn set_world(&mut self, clock: &world::Clock) { self.host_edit();
        self.flush_ticks();
        let seed = clock.stream(0, "soc-rng").next_u64();
        self.periph.rng = esp_periph::Rng::from_seed64(seed);
        self.periph.wifi_mac.air.set_clock(*clock);
    }
    fn attach_wifi(&mut self, cfg: world::wifi::ApConfig, nat: Option<world::net::nat::Nat>) -> Result<(), String> { self.host_edit();
        self.periph.wifi_mac.air.attach_new(cfg, nat, self.debug.has("wifi-frames"), self.debug.has("net"), self.debug.has("air"));
        Ok(())
    }
    fn set_ethernet_relay(&mut self, enabled: bool) -> Result<(), String> { self.host_edit();
        self.periph.wifi_mac.air.set_relay(enabled);
        Ok(())
    }
    fn take_ethernet_frames(&mut self) -> Vec<Vec<u8>> { self.host_edit();
        self.periph.wifi_mac.air.take_relay_frames()
    }
    fn receive_ethernet_frame(&mut self, frame: &[u8]) -> Result<(), String> { self.host_edit();
        self.periph.wifi_mac.air.receive_relay_frame(frame)
    }
    fn cycles(&self) -> u64 { self.cycles }
    fn cpu_cycles_in(&self, time: u64) -> u64 { self.cpu_clock.cycles_in(time) }
    fn next_deadline(&self) -> Option<u64> {
        // the timers as they read once the deferred device time is delivered
        let timer = self.dtime.timer(|| esp_periph::mmio::Dispatch::cycles_until_deadline_after(&self.periph, self.dtime.pending()));
        let board = self.dtime.board(|| self.board.next_deadline()).map(|at| at.saturating_sub(self.cycles).max(1));
        timer.into_iter().chain(board).min()
    }
    fn irq_dirty(&mut self) -> &mut bool { &mut self.irq_dirty }
    fn refresh_irq(&mut self) -> bool { SocBus::refresh_lines(self); true }
    fn take_host_event(&mut self) -> bool { self.periph.radio.take_tx_started() }
    fn misc(&mut self) -> &mut Misc { &mut self.periph.misc }
    fn load_bytes(&mut self, addr: u32, data: &[u8]) -> Result<(), String> { self.host_edit(); SocBus::load_bytes(self, addr, data) }
    fn write_flash(&mut self, offset: usize, data: &[u8]) -> Result<(), String> { self.host_edit(); SocBus::write_flash(self, offset, data) }
    /// Copy the RAM segments and map the flash-resident ones through the MMU, as the 2nd-stage
    /// bootloader would. One flat window for code and data makes this straightforward here;
    /// the system registers the bootloader would have set up are not preset, so this is a
    /// shortcut for firmware that does not depend on them.
    fn boot_app(&mut self, app_off: usize) -> Result<u32, String> { self.host_edit();
        let image = self.flash.get(app_off..).ok_or("app offset beyond flash")?;
        let img = esp_soc::image::parse(image)?;
        self.periph.lpsys.wdt.booted();
        let shift = self.page_shift();
        for s in &img.segments {
            let start = app_off + s.file_off as usize;
            let end = start + s.len as usize;
            if end > self.flash.len() { return Err("segment beyond flash".into()); }
            if (FLASH_LOW..FLASH_HIGH).contains(&s.load_addr) {
                let mask = (1u32 << shift) - 1;
                if (s.load_addr & mask) != (start as u32 & mask) {
                    return Err(format!("segment {:#x} not page-aligned with flash offset {:#x}", s.load_addr, start));
                }
                let window_end = FLASH_LOW + ((MMU_ENTRIES as u32) << shift);
                if !s.load_addr.checked_add(s.len).is_some_and(|end| end <= window_end) {
                    return Err("segment beyond the flash window".into());
                }
                let first_page = (start as u32) >> shift;
                let npages = ((s.load_addr & mask) + s.len + mask) >> shift;
                for i in 0..npages {
                    let idx = (((s.load_addr - FLASH_LOW) >> shift) + i) as usize;
                    self.mmu[idx] = MMU_VALID | ((first_page + i) & 0x1ff);
                }
                self.mmu_changed();
            } else {
                let data = self.flash[start..end].to_vec();
                SocBus::load_bytes(self, s.load_addr, &data)?;
            }
        }
        Ok(img.entry)
    }
    /// Digital peripherals re-created; SRAM, the LP domain and the efuses kept.
    fn reboot(&mut self, mac: [u8; 6]) -> u32 { self.host_edit();
        if let Some((off, original)) = self.ble.original_flash.take() { self.flash[off..off + original.len()].copy_from_slice(&original); self.flash_written(off, original.len()); }
        self.ble.reset();
        let cause = self.periph.lpsys.reset_cause;
        let old = std::mem::replace(&mut self.periph, periph::Peripherals::new(mac));
        let p = &mut self.periph;
        p.efuse = old.efuse;
        // the SDIO slave's lines to the host are the board's: the same link, its card reset
        p.sdio = esp_periph::sdio_slave::SdioSlave::new(old.sdio.link.clone());
        p.sdio.link.lock().unwrap().reset_card();
        p.adc.analog = old.adc.analog;
        p.misc.log_unknown = old.misc.log_unknown;
        p.usb.keep_host(&old.usb, cause == esp_periph::RST_POWERON);
        // The LP domain is not reset by a CPU or system reset: the STORE registers, the RTC
        // timer and the watchdog keep running, and the ROM reads the cause from LP_CLKRST. A
        // power-on reset (the chip's enable pulled low: a co-processor its host restarts) resets
        // it too, as at power-up: no watchdog the last boot armed and no STORE word survive.
        if cause != esp_periph::RST_POWERON { p.lpsys = old.lpsys; p.pmu = old.pmu; }
        p.pmu.digital_reset();
        p.lpsys.sw_reset = false;
        p.lpsys.wdt = periph::LpSys::new_wdt();            // the watchdog disarmed by the reset
        p.lpsys.reset_cause = cause;
        p.assist_debug.saved_pc = old.misc.cur_pc;   // where the core was when the reset took effect
        // The flash chip is on the board, not in the chip: its JEDEC capacity survives a reset.
        p.spi0.0.jedec = old.spi0.0.jedec;
        p.spi1.0.jedec = old.spi1.0.jedec;
        p.gpio.restore_external(&old.gpio);
        // The access point and the network behind it are the world outside the chip.
        p.wifi_mac.air = old.wifi_mac.air.surviving_reboot();
        p.rng.continue_from(&old.rng); p.wifi_mac.log = old.wifi_mac.log;
        self.mmu = [0; MMU_ENTRIES];
        self.mmu_index = 0;
        self.mmu_power_ctrl = 0;
        self.mmu_changed();
        self.refresh_cpu_clock();
        self.attach_board_devices();
        self.deliver_pwm();                 // the PWM units are reset: no pin carries a signal
        cause
    }
    fn sw_reset(&self) -> bool { self.periph.lpsys.sw_reset }
    fn request_reset(&mut self, cause: u32) { self.host_edit(); self.periph.lpsys.sw_reset = true; self.periph.lpsys.reset_cause = cause; }
    fn reset_cause(&self) -> u32 { self.periph.lpsys.reset_cause }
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
    fn analog_set(&mut self, pin: u8, src: esp_periph::AnalogSource) { self.host_edit(); self.periph.adc.analog.set(pin, src); }
    fn adc_set_raw(&mut self, pin: u8, raw: u16) -> bool { self.host_edit(); pin <= 6 && self.periph.adc.analog.set_raw(pin, raw) }
    fn adc_observation(&self, pin: u8) -> Option<esp_periph::AdcObservation> {
        (pin <= 6).then(|| self.periph.adc.analog.observation(pin))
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
        let cap = bytes.trailing_zeros() as u8; self.periph.spi1.0.jedec[2] = cap; self.periph.spi0.0.jedec[2] = cap;
    }
    fn set_strap(&mut self, v: u32) { self.host_edit(); self.periph.gpio.latch_straps(v); }
    fn stop_boot_watchdog(&mut self) { self.host_edit(); self.periph.lpsys.wdt.booted(); }
    fn straps(&self) -> &'static esp_soc::straps::Straps { &STRAPS }
    fn pads(&mut self) -> Option<&mut esp_periph::Gpio> { self.host_edit(); Some(&mut self.periph.gpio) }
    fn uart(&mut self, n: usize) -> Option<&mut esp_periph::Uart> { self.host_edit(); self.periph.uart.get_mut(n) }
    fn download_forced(&mut self) -> bool { self.host_edit(); self.periph.usb.download || self.periph.lpsys.ram.read(0x434) >> 30 & 1 != 0 }
    fn usb_lines(&mut self, dtr: bool, rts: bool) { self.host_edit();
        let before = self.periph.usb.irq();
        if self.periph.usb.host_lines(dtr, rts) { esp_soc::SocBus::request_reset(self, RST_USB_UART); }
        self.irq_dirty |= before != self.periph.usb.irq();
    }
    fn set_reset_cause(&mut self, c: u32) { self.host_edit(); self.periph.lpsys.reset_cause = c; }
    fn set_debug(&mut self, f: &esp_soc::DebugFlags) {
        self.debug = f.clone();
        for area in f.iter() { esp_periph::Dispatch::debug(&mut self.periph, area, true); }
        self.periph.misc.log_all = f.has("mmio");
        if f.has("pcs") { self.pc_hist = Some(Default::default()); }
    }
    fn observe_gpio(&mut self, on: bool) { self.gpio_events = if on { Some(Vec::new()) } else { None }; }
    fn take_gpio_events(&mut self) -> Vec<(u64, u8, bool)> { self.gpio_events.as_mut().map(std::mem::take).unwrap_or_default() }
    fn gpio_input(&self) -> u64 { self.periph.gpio.input }
    fn gpio_state(&self, pin: u8) -> Option<esp_soc::GpioState> {
        if pin > 30 { return None; }
        let mux = self.periph.io_mux.read(4 + u32::from(pin) * 4);
        Some(esp_soc::GpioState::new(
            self.periph.gpio.out & (1u64 << pin) != 0,
            self.periph.gpio.enable & (1u64 << pin) != 0,
            mux & (1 << 8) != 0,
            mux & (1 << 7) != 0,
        ))
    }
    fn pwm_output(&self, pin: u8) -> Option<(f64, u32)> { self.periph.ledc.output(&self.periph.gpio, pin).or_else(|| self.periph.mcpwm.output(&self.periph.gpio, pin)) }

    fn board(&mut self) -> &mut dyn BoardModel { self.host_edit(); &mut *self.board }
    fn board_ref(&self) -> &dyn BoardModel { &*self.board }
    fn take_audio(&mut self) -> Option<(Vec<i16>, u32, u8)> {
        let i2s = esp_periph::i2s::take_host_audio([&mut self.periph.i2s]);
        self.pwm.speaker.host_audio(self.cycles, i2s, &mut *self.board)
    }
    fn flash_image(&self) -> &[u8] { &self.flash }
    fn wifi_state(&self) -> String { self.periph.wifi_mac.air.host_state() }
    fn irq_sources_of(&self, _core: usize, line: u32) -> Vec<usize> { (0..src::COUNT).filter(|&s| self.periph.intmtx.map[s] == line).collect() }
    fn report(&self) -> String {
        let mut r = Vec::new();
        if self.periph.spi2.transfers > 0 { r.push(format!("[emu] spi2: {} transfers", self.periph.spi2.transfers)); }
        let i2s = &self.periph.i2s;
        if i2s.frames_out + i2s.frames_in > 0 { r.push(format!("[emu] i2s: {} frames out at {} Hz, {} frames in", i2s.frames_out, i2s.sample_rate, i2s.frames_in)); }
        if self.periph.rmt.rmt.tx_count > 0 { r.push(format!("[emu] rmt: {} transmissions", self.periph.rmt.rmt.tx_count)); }
        if self.periph.radio.scans > 0 { r.push(format!("[emu] 802.15.4: {} energy scans, last channel {} = {} dBm", self.periph.radio.scans, self.periph.radio.channel(), self.periph.radio.ed_rss)); }
        let b = self.board.report(); if !b.is_empty() { r.push(b); }
        r.extend(self.pwm.speaker.report());
        let wifi = self.periph.wifi_mac.air.report();
        if !wifi.is_empty() { r.push(wifi); }
        if let Some(h) = &self.pc_hist {
            let mut v: Vec<_> = h.iter().collect();
            v.sort_by(|a, b| b.1.cmp(a.1));
            r.extend(v.iter().take(24).map(|(pc, n)| format!("[emu] pcs {:#010x}: {}", pc, n)));
        }
        r.join("\n")
    }
}
