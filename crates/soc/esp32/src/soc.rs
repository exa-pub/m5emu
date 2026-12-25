//! The classic ESP32 as a `Soc`: two LX6 cores on `bus::SocBus`, and the questions the machine
//! asks its bus (console, reset, app boot, board, audio, interrupt routing).
use crate::bus::{self, SocBus, DRAM_LOW, DROM_HIGH, DROM_LOW, IROM_HIGH, IROM_LOW, MMU_INVALID, MMU_PSRAM_FIRST, SRC_FLASH};
use crate::periph::{self, NUM_SOURCES, RST_POWERON};
use esp_periph::Misc;
use esp_soc::{BoardModel, CoreState, Soc};
use xtensa_lx7::state::ps;
use xtensa_lx7::Cpu;

#[derive(emu_snap::Snap)]
pub struct Esp32;
pub type Machine = esp_soc::Machine<Esp32>;

pub const FLASH_SIZE: usize = 16 << 20;
pub const PSRAM_SIZE: usize = 8 << 20;

/// What varies between ESP32 modules: the package (which the efuses report and firmware
/// reads to tell boards apart) and the memories bonded or soldered to it.
#[derive(Clone, Copy, Debug, emu_snap::Snap)]
pub struct ChipConfig { pub flash_bytes: usize, pub psram_bytes: usize, /// EFUSE_RD_CHIP_VER_PKG: 0 = D0WDQ6, 5 = PICO-D4, 6 = PICO-V3-02, 7 = D0WDR2-V3
    pub package: u32 }
impl Default for ChipConfig { fn default() -> Self { ChipConfig { flash_bytes: FLASH_SIZE, psram_bytes: PSRAM_SIZE, package: 0 } } }

/// EFUSE_RD_CHIP_VER_PKG for a package, by Espressif's name for it (the `-V3` of a chip
/// revision may be left out).
pub fn package_code(name: &str) -> Option<u32> {
    let name = name.to_ascii_uppercase();
    Some(match name.strip_suffix("-V3").unwrap_or(&name) {
        "ESP32-D0WDQ6" => 0,
        "ESP32-D0WD" | "ESP32-D0WDQ5" => 1,
        "ESP32-D2WD" | "ESP32-D2WDQ5" => 2,
        // EFUSE_RD_CHIP_VER_PKG_ESP32D0WDR2V3 (IDF v5.5 soc/esp32/include/soc/efuse_defs.h L42)
        "ESP32-D0WDR2" => 7,
        "ESP32-U4WDH" => 4,
        "ESP32-PICO-D4" => 5,
        "ESP32-PICO-V3-02" | "ESP32-PICO-V3" => 6,
        _ => return None,
    })
}

/// A machine with 16 MB of flash, 8 MB of PSRAM and nothing on the pins (`bus.set_board` adds a board).
pub fn machine(mac: [u8; 6]) -> Machine { machine_with(mac, ChipConfig::default()) }
pub fn machine_with(mac: [u8; 6], chip: ChipConfig) -> Machine {
    let mut bus = SocBus::new(chip.flash_bytes, chip.psram_bytes, mac);
    bus.periph.efuse.set_package(chip.package);
    let mut m = Machine::new(mac, bus);
    m.set_debug(&esp_soc::DebugFlags::from_env());
    m
}

fn new_cpu(i: usize) -> Cpu {
    let mut c = Cpu::new(if i == 0 { 0xCDCD } else { 0xABAB });
    c.lx6 = true;
    c
}

impl Soc for Esp32 {
    type Core = Cpu;
    type Bus = SocBus;
    const NAME: &'static str = "esp32";
    /// The second-stage bootloader sits at 0x1000 on this chip.
    const BOOTLOADER_OFFSET: usize = 0x1000;
    const ROM_ELF: &'static str = "esp32_rev300_rom.elf";
    const CPU_HZ: u64 = periph::CPU_HZ;
    const CORES: usize = 2;
    const IDLE_CHUNK: u64 = 64 * 8;
    const ROM_DATA_TABLE: &'static [&'static str] = &["_data_start"];
    // ESP-IDF's btdm_controller_mem_init (components/bt/controller/esp32/bt.c) copies the BT
    // controller's .data from `_data_start_btdm_rom`, the word at 0x4000d4f4 (esp32.rom.ld)
    // that holds 0x4000d890, the image's place in the ROM.
    const ROM_DATA_IMAGES: &'static [(&'static str, u32)] = &[(".data_btdm", 0x4000_d4f4)];
    fn new_core(i: usize) -> Cpu { new_cpu(i) }
    /// CPENABLE leaves reset with the FPU (coprocessor 0) enabled. This is inferred, not read
    /// off a chip: neither the mask ROM nor the second-stage bootloader writes the register, and
    /// firmware built on esp-hal (whose interrupt entry saves FCR, FSR and f0..f15 without ever
    /// enabling the coprocessor) runs on the real chip. With 0 here its first interrupt ends in
    /// an endless "coprocessor 0 disabled" double exception. ESP-IDF cannot tell the difference:
    /// FreeRTOS writes CPENABLE itself.
    fn reset_core(c: &mut Cpu, i: usize) { Cpu::reset(c); c.lx6 = true; c.cpenable = 1; if i == 1 { c.prid = 0xABAB; } }
    fn boot_core(c: &mut Cpu, entry: u32) {
        Cpu::reset(c);
        c.lx6 = true;
        c.cpenable = 1;
        c.pc = entry;
        c.ps = ps::WOE | ps::UM;          // windows enabled, user vector; INTLEVEL 0
        c.vecbase = 0x4000_0000;
        c.set_ar(1, 0x3FFE_3F20);         // the bootloader's stack, in SRAM 1
        c.set_ar(0, 0);
    }
    fn irqs(bus: &SocBus, out: &mut [u32]) { let (l0, l1) = bus.periph.cpu_lines_both(); out[0] = l0; out[1] = l1; }
    /// The PRO CPU always runs. The APP CPU is held by DPORT_APPCPU_CTRL (reset, clock gate,
    /// stall) and by the RTC's stall magic.
    fn core_state(bus: &SocBus, core: usize) -> CoreState {
        if bus.periph.rtc.sleep.asleep { return CoreState::Held; }
        if core == 0 { return CoreState::Running; }
        let [reset, clock, stall, _] = bus.periph.dport.appcpu;
        if reset & 1 != 0 { CoreState::Reset }
        else if clock & 1 != 0 && stall & 1 == 0 && !bus.periph.rtc.app_stalled() { CoreState::Running }
        else { CoreState::Held }
    }
}

/// ESP32 TRM v5.9, GPIO_STRAP_REG: bits 5 to 0 are MTDI, GPIO0, GPIO2, GPIO4, MTDO, GPIO5; pulls: the
/// datasheet's table of strapping pins.
pub const STRAPS: esp_soc::straps::Straps = {
    use esp_soc::straps::{strap, Straps};
    Straps { pins: &[strap(0, 5, true), strap(1, 15, true), strap(2, 4, false), strap(3, 2, false), strap(4, 0, true), strap(5, 12, false)], boot: 4, forced: None }
};

impl esp_soc::SocBus for SocBus {
    // the commands go to the world's central, which connects to the chip's own controller on the air
    fn ble_enabled(&self) -> bool { true }
    fn ble_pending_commands(&self) -> usize { self.air_host.pending_commands() }
    fn ble_command(&mut self, command: &str) -> Result<(), String> {
        let result = self.air_host.command(command);
        for line in self.air_host.drain_log() { eprintln!("[ble] t={:.6}s {line}", self.cycles as f64 / crate::periph::CPU_HZ as f64); }
        result
    }
    fn world_command(&mut self, cmd: &str) -> Result<String, String> {
        self.flush_ticks();
        let now_us = esp_soc::SocBus::cycles(self) / (crate::periph::CPU_HZ / 1_000_000);
        let r = self.periph.wifi.air.command(cmd, now_us);
        self.refresh_tick_budget();
        r
    }
    fn set_world(&mut self, clock: &world::Clock) {
        self.flush_ticks();
        let seed = clock.stream(0, "soc-rng").next_u64();
        self.periph.wdev = crate::periph::Wdev::seeded(seed);
        self.periph.wifi.air.set_clock(*clock);
    }
    fn attach_wifi(&mut self, cfg: world::wifi::ApConfig, nat: Option<world::net::nat::Nat>) -> Result<(), String> {
        self.flush_ticks();
        self.periph.wifi.air.attach_new(cfg, nat, self.debug.has("wifi-frames"), self.debug.has("net"), self.debug.has("air"));
        self.refresh_tick_budget();
        Ok(())
    }
    fn set_ethernet_relay(&mut self, enabled: bool) -> Result<(), String> { self.flush_ticks(); self.periph.wifi.air.set_relay(enabled); Ok(()) }
    fn take_ethernet_frames(&mut self) -> Vec<Vec<u8>> { self.flush_ticks(); self.periph.wifi.air.take_relay_frames() }
    fn receive_ethernet_frame(&mut self, frame: &[u8]) -> Result<(), String> { self.flush_ticks(); self.periph.wifi.air.receive_relay_frame(frame) }
    fn cycles(&self) -> u64 { self.cycles }
    fn next_deadline(&self) -> Option<u64> { Some(SocBus::next_deadline(self)) }
    fn next_event(&self) -> Option<u64> { SocBus::next_event(self) }
    fn cpu_cycles_in(&self, time: u64) -> u64 { self.cpu_clock.cycles_in(time) }
    fn core_resets(&self) -> u32 { u32::from(self.periph.rtc.app_reset) << 1 }
    fn core_resets_taken(&mut self) { self.periph.rtc.app_reset = false; }
    fn irq_dirty(&mut self) -> &mut bool { &mut self.irq_dirty }
    fn refresh_irq(&mut self) -> bool {
        let dirty = self.periph.lines_dirty() || self.periph.intmatrix_dirty;
        self.periph.intmatrix_dirty = false;
        dirty
    }
    fn flush_ticks(&mut self) { SocBus::flush_ticks(self) }
    fn touch_input(&mut self, x: u16, y: u16, down: bool) {
        self.board.touch_at(self.cycles, x, y, down);
        // the touch controller's interrupt line follows at once
        self.irq_dirty |= esp_soc::gpio::deliver_board_inputs(&mut *self.board, &mut self.periph.gpio.g, &mut self.gpio_events, self.cycles);
        self.refresh_tick_budget();
    }
    fn misc(&mut self) -> &mut Misc { &mut self.periph.misc }
    fn load_bytes(&mut self, addr: u32, data: &[u8]) -> Result<(), String> {
        // The ROM ELF's first segment carries its own headers to just below the first RAM
        // address; only the part that lands in RAM exists.
        if (0x3FFA_0000..DRAM_LOW).contains(&addr) {
            let skip = (DRAM_LOW - addr) as usize;
            return if skip < data.len() { SocBus::load_bytes(self, DRAM_LOW, &data[skip..]) } else { Ok(()) };
        }
        SocBus::load_bytes(self, addr, data)
    }
    fn write_flash(&mut self, offset: usize, data: &[u8]) -> Result<(), String> {
        let target = self.flash.get_mut(offset..).and_then(|tail| tail.get_mut(..data.len())).ok_or("flash image too large")?;
        target.copy_from_slice(data);
        self.note_written(SRC_FLASH, offset, data.len());
        Ok(())
    }
    /// Copy the RAM segments and map the flash ones through the MMU, as the second-stage
    /// bootloader would; returns the entry point.
    fn boot_app(&mut self, app_off: usize) -> Result<u32, String> {
        let image = self.flash.get(app_off..).ok_or("app offset beyond flash")?;
        let img = esp_soc::image::parse(image)?;
        for s in &img.segments {
            let start = app_off + s.file_off as usize;
            let end = start + s.len as usize;
            if end > self.flash.len() { return Err("segment beyond flash".into()); }
            let mapped = (DROM_LOW..DROM_HIGH).contains(&s.load_addr) || (IROM_LOW..IROM_HIGH).contains(&s.load_addr);
            if mapped {
                if (s.load_addr & 0xffff) != (start as u32 & 0xffff) { return Err(format!("segment {:#x} not page-aligned with flash offset {:#x}", s.load_addr, start)); }
                let first_entry = (if s.load_addr < DROM_HIGH { (s.load_addr - DROM_LOW) >> 16 } else { 64 + ((s.load_addr - bus::ROM0_LOW) >> 16) }) as usize;
                let pages = (((s.load_addr & 0xffff) + s.len + 0xffff) >> 16) as usize;
                for i in 0..pages {
                    if first_entry + i >= MMU_PSRAM_FIRST { return Err("segment beyond the flash window".into()); }
                    let page = ((start >> 16) + i) as u32;
                    self.mmu[0][first_entry + i] = page; self.mmu[1][first_entry + i] = page;
                }
                self.invalidate_tlb();
            } else {
                let data = self.flash[start..end].to_vec();
                SocBus::load_bytes(self, s.load_addr, &data)?;
            }
        }
        self.periph.rtc.wdt.booted();
        // what the bootloader leaves behind: both caches enabled with the flash regions unmasked
        self.periph.dport.ram.write(0x040, 1 << 3); self.periph.dport.ram.write(0x058, 1 << 3);
        self.periph.dport.ram.write(0x044, 0x8e2); self.periph.dport.ram.write(0x05c, 0x8e2);
        Ok(img.entry)
    }
    /// Digital peripherals re-created, cache MMU invalid; RAM, the RTC domain, the eFuses and
    /// whatever hangs off the pins survive, as on silicon. Returns the cause the ROM will report.
    fn reboot(&mut self, mac: [u8; 6]) -> u32 {
        self.flush_ticks();
        let cause = self.periph.rtc.reset_cause;
        if let Some(c) = &mut self.ext_cache { c.reset(); }
        let old = std::mem::replace(&mut self.periph, periph::Peripherals::new(mac));
        let p = &mut self.periph;
        p.wifi.air = old.wifi.air.surviving_reboot();
        p.wdev.continue_from(&old.wdev);
        p.efuse = old.efuse;
        // A reset of the CPU alone (its cause: software 12, a watchdog's CPU stage 11, 13, 17)
        // leaves the digital peripherals running: pads keep their levels and a PWM goes on
        // (ESP-IDF's test `LEDC continue work after software reset`). The others are reset here
        // too, which on the chip ESP-IDF's `esp_restart_noos` does through their reset bits.
        if matches!(cause, 11 | 12 | 13 | 17) {
            p.gpio = old.gpio;
            p.io_mux = old.io_mux;
            p.ledc = old.ledc;
            p.mcpwm = old.mcpwm;
            // the clock gates and resets of the peripherals: ESP-IDF resets at its start only what
            // it finds gated then (esp_system/port/soc/esp32/clk.c `esp_perip_clk_init`)
            for off in [0xc0, 0xc4, 0xcc, 0xd0] { p.dport.ram.write(off, old.dport.ram.read(off)); }
        } else {
            p.gpio.g.restore_external(&old.gpio.g);
        }
        p.misc.log_unknown = old.misc.log_unknown;
        for i in 0..2 { p.spi[i].jedec = old.spi[i].jedec; p.spi[i].status = old.spi[i].status; }
        // the RTC domain (registers, the slow clock) survives all but a power-on; what the host set
        // at the ADC's pads is outside the chip
        if cause == RST_POWERON { p.rtc.adc_raw = old.rtc.adc_raw; p.rtc.log = old.rtc.log; } else { p.rtc = old.rtc; }
        p.rtc.sw_reset = false;
        p.rtc.set_reset_state(cause);
        p.rtc.reset_cause = RST_POWERON;
        p.rtc.wdt = periph::Rtc::new().wdt;               // the watchdog as at reset: the ROM runs under its flash-boot mode
        p.rtc.io.apply(&p.rtc.ram, 0x400, &mut p.gpio.g);
        p.apply_holds();
        // captured audio continues across the reset
        for (new, old) in p.i2s.iter_mut().zip(old.i2s) { new.keep_capture(old); }
        for table in &mut self.mmu { table.fill(MMU_INVALID); }
        self.invalidate_tlb();
        self.refresh_cpu_clock();           // DPORT and APB_CTRL are back at their reset values
        self.attach_board_devices();
        self.refresh_tick_budget();
        self.irq_dirty = true;
        for area in self.debug.iter() { esp_periph::Dispatch::debug(&mut self.periph, area, true); }
        self.periph.btcore.set_air_log(self.debug.has("ble") || self.debug.has("bt"));
        self.periph.wifi.air.bt.debug = self.debug.has("bt");
        self.periph.misc.log_all = self.debug.has("mmio");
        cause
    }
    fn sw_reset(&self) -> bool { self.periph.rtc.sw_reset }
    fn request_reset(&mut self, cause: u32) { self.periph.rtc.sw_reset = true; self.periph.rtc.reset_cause = cause; }
    fn reset_cause(&self) -> u32 { self.periph.rtc.reset_cause }
    fn last_fault(&self) -> Option<(u32, bool)> { self.last_fault }
    /// This chip has no USB-Serial/JTAG: the first stream is always empty.
    fn console_take(&mut self) -> [Vec<u8>; 4] {
        [Vec::new(), std::mem::take(&mut self.periph.uart[0].u.tx_out), std::mem::take(&mut self.periph.uart[1].u.tx_out), std::mem::take(&mut self.periph.uart[2].u.tx_out)]
    }
    /// Host console input goes to UART0, where the USB bridge of every ESP32 board is wired.
    fn serial_input(&mut self, data: &[u8]) { esp_soc::SocBus::uart_input(self, 0, data); }
    fn uart_input(&mut self, n: usize, data: &[u8]) {
        let Some(u) = self.periph.uart.get_mut(n) else { return };
        if n < 2 && !data.is_empty() { self.periph.rtc.sleep.uart_input |= 1 << n; }
        let before = u.irq();
        u.host_input(data);
        self.irq_dirty |= before != u.irq();
    }
    fn uart_line_input(&mut self, n: usize, data: &[u8]) {
        let Some(u) = self.periph.uart.get_mut(n) else { return };
        if n < 2 && !data.is_empty() { self.periph.rtc.sleep.uart_input |= 1 << n; }
        let before = u.irq();
        u.u.host_input(data);
        self.irq_dirty |= before != u.irq();
    }
    fn adc_set_raw(&mut self, pin: u8, raw: u16) -> bool {
        if pin >= 40 || raw > 4095 { return false; }
        self.periph.rtc.adc_raw[pin as usize] = Some(raw);
        true
    }
    fn gpio_release_input(&mut self, pin: u8) {
        self.irq_dirty |= esp_soc::gpio::release_and_report(&mut self.periph.gpio.g, &mut self.gpio_events, self.cycles, pin);
        self.refresh_tick_budget();
    }
    fn gpio_set_input(&mut self, pin: u8, level: bool) {
        self.irq_dirty |= self.periph.gpio.g.set_input(pin, level);
        self.refresh_tick_budget();
        if let Some(ev) = &mut self.gpio_events { ev.push((self.cycles, pin, level)); }
    }
    fn set_flash_size(&mut self, bytes: usize) { self.flash = vec![0xff; bytes]; self.set_flash_jedec(); self.rebuild_page_table(); }
    fn set_psram_size(&mut self, bytes: usize) -> Result<(), String> { self.psram = vec![0; bytes]; self.rebuild_page_table(); Ok(()) }
    fn set_strap(&mut self, v: u32) { self.periph.gpio.g.latch_straps(v); }
    fn stop_boot_watchdog(&mut self) { self.periph.rtc.wdt.booted(); }
    fn straps(&self) -> &'static esp_soc::straps::Straps { &STRAPS }
    fn pads(&mut self) -> Option<&mut esp_periph::Gpio> { Some(&mut self.periph.gpio.g) }
    fn uart(&mut self, n: usize) -> Option<&mut esp_periph::Uart> { self.periph.uart.get_mut(n).map(|u| &mut u.u) }
    fn set_reset_cause(&mut self, c: u32) { self.periph.rtc.set_reset_state(c); }
    fn report(&self) -> String {
        let p = &self.periph;
        let mut s = String::new();
        for i in &p.i2s {
            if i.frames_out + i.frames_in == 0 { continue; }
            let tone = i.loudest_tone().map_or(String::new(), |(hz, db)| format!(" (loudest {hz:.0} Hz at {db:.1} dBFS)"));
            s += &format!("[emu] i2s{}: {} frames out at {} Hz{tone}, {} frames in at {} Hz\n", i.index, i.frames_out, i.tx_rate(), i.frames_in, i.rx_rate());
        }
        let c = &p.i2s[0].camera;
        if c.frames > 0 { s += &format!("[emu] i2s0 camera: {} VSYNCs, {} bytes delivered, {} frames cut short\n", c.frames, c.delivered, c.lost); }
        for spi in &p.spi { if spi.transfers > 0 { s += &format!("[emu] spi{}: {} transactions\n", spi.index, spi.transfers); } }
        { let r = self.board.report(); if !r.is_empty() { s += &r; s += "\n"; } }
        if let Some(c) = &self.ext_cache {
            let st = c.stats;
            s += &format!("[emu] flash / PSRAM cache: {} hits, {} flash misses, {} PSRAM misses, {} write-backs; the CPUs stalled {:.3} s on it\n",
                          st.hits, st.flash_misses, st.psram_misses, st.writebacks, st.cycles as f64 / 240e6);
        }
        if let Some(r) = self.speaker.report() { s += &r; s += "\n"; }
        { let w = p.wifi.air.report(); if !w.is_empty() { s += &w; s += "\n"; } }
        if p.btcore.adv_sent() + p.btcore.received() > 0 { s += &format!("[emu] bluetooth: {} advertising PDUs sent, {} received\n", p.btcore.adv_sent(), p.btcore.received()); }
        if p.aes.blocks + p.sha.blocks + p.rsa.ops > 0 { s += &format!("[emu] crypto: {} AES blocks, {} SHA blocks, {} RSA/MPI operations\n", p.aes.blocks, p.sha.blocks, p.rsa.ops); }
        s.trim_end().to_string()
    }
    fn set_debug(&mut self, f: &esp_soc::DebugFlags) {
        self.debug = f.clone();
        for area in f.iter() { esp_periph::Dispatch::debug(&mut self.periph, area, true); }
        self.periph.btcore.set_air_log(f.has("ble") || f.has("bt"));
        self.periph.wifi.air.bt.debug = f.has("bt");
        self.periph.misc.log_all = f.has("mmio");
    }
    fn observe_gpio(&mut self, on: bool) { self.gpio_events = if on { Some(Vec::new()) } else { None }; }
    fn take_gpio_events(&mut self) -> Vec<(u64, u8, bool)> { self.gpio_events.as_mut().map(std::mem::take).unwrap_or_default() }
    fn gpio_input(&self) -> u64 { self.periph.gpio.g.input }
    fn gpio_state(&self, pin: u8) -> Option<esp_soc::GpioState> {
        if pin >= 40 || (28..=31).contains(&pin) || pin == 20 || pin == 24 { return None; }
        let g = &self.periph.gpio.g;
        let mux = periph::io_mux_offset(pin).map_or(0, |off| self.periph.io_mux.read(off));
        Some(esp_soc::GpioState::new(g.out & (1u64 << pin) != 0, g.enable & (1u64 << pin) != 0, mux & (1 << 8) != 0, mux & (1 << 7) != 0))
    }
    fn board(&mut self) -> &mut dyn BoardModel { &mut *self.board }
    fn board_ref(&self) -> &dyn BoardModel { &*self.board }
    /// Sound for the host: what the I2S transmitters sent, or, on a board with a speaker on a
    /// pin, what that pin carried (`PinSpeaker::host_audio`).
    fn take_audio(&mut self) -> Option<(Vec<i16>, u32, u8)> {
        let i = usize::from(self.periph.i2s[1].frames_out > self.periph.i2s[0].frames_out);
        let dev = &mut self.periph.i2s[i];
        let (rate, channels) = (dev.tx_rate(), dev.channels() as u8);
        let i2s = (!dev.pcm.is_empty()).then(|| (std::mem::take(&mut dev.pcm), rate, channels));
        if self.speaker.pin.is_none() { return i2s; }
        let now = self.cycles;
        self.speaker.host_audio(now, i2s, &mut *self.board)
    }
    fn flash_image(&self) -> &[u8] { &self.flash }
    fn wifi_state(&self) -> String { self.periph.wifi.air.host_state() }
    fn irq_sources_of(&self, core: usize, line: u32) -> Vec<usize> { (0..NUM_SOURCES).filter(|&s| self.periph.dport.map[core][s] == line).collect() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use esp_soc::SocBus as _;

    #[test]
    fn packages_read_as_idf_numbers_them() {
        // IDF v5.5 soc/esp32/include/soc/efuse_defs.h L35-42
        assert_eq!(package_code("ESP32-D0WDQ6-V3"), Some(0));
        assert_eq!(package_code("ESP32-PICO-D4"), Some(5));
        assert_eq!(package_code("ESP32-PICO-V3-02"), Some(6));
        assert_eq!(package_code("ESP32-D0WDR2-V3"), Some(7));
    }

    #[test]
    fn the_app_cpu_starts_held_in_reset_and_runs_when_released() {
        let mut b = SocBus::new(1 << 20, 0, [0; 6]);
        assert_eq!(Esp32::core_state(&b, 0), CoreState::Running);
        assert_eq!(Esp32::core_state(&b, 1), CoreState::Reset);
        use emu_core::Bus;
        b.write32(0x3FF0_0030, 1).unwrap();                 // clock gate open
        b.write32(0x3FF0_002C, 0).unwrap();                 // out of reset
        assert_eq!(Esp32::core_state(&b, 1), CoreState::Running);
        b.write32(0x3FF0_0034, 1).unwrap();                 // stalled
        assert_eq!(Esp32::core_state(&b, 1), CoreState::Held);
    }

    #[test]
    fn a_reboot_keeps_the_rtc_domain_and_reports_the_cause() {
        let mut b = SocBus::new(1 << 20, 0, [0; 6]);
        use emu_core::Bus;
        b.write32(0x3FF4_804C, 0xdead_beef).unwrap();       // RTC_CNTL_STORE0
        b.write32(0x3FF4_4020, 0xff).unwrap();              // GPIO enables
        b.write32(0x3FF4_8000, 1 << 5).unwrap();            // software CPU reset
        assert!(b.sw_reset());
        assert_eq!(b.reboot([0; 6]), periph::RST_SW_CPU);
        assert_eq!(b.read32(0x3FF4_804C), Ok(0xdead_beef));
        assert_eq!(b.read32(0x3FF4_8034).unwrap() & 0x3f, periph::RST_SW_CPU);
        assert_eq!(b.read32(0x3FF4_4020), Ok(0xff), "a reset of the CPU leaves the pads alone");
        b.write32(0x3FF4_8000, 1 << 31).unwrap();           // SW_SYS_RST: the digital core
        assert_eq!(b.reboot([0; 6]), periph::RST_SW_SYS);
        assert_eq!(b.read32(0x3FF4_4020), Ok(0));
        assert!(!b.sw_reset());
    }
}
