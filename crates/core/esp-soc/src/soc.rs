//! What a chip provides to `Machine`: its cores, and a bus that also answers the machine's
//! questions about console output, reset, boot, the board, audio and interrupt routing.
use crate::board::BoardModel;
use emu_core::{Bus, Core, LifecycleKind};
use esp_periph::Misc;

/// Why `Machine::run` returned.
#[derive(Clone, Debug, emu_snap::Snap)]
pub enum Stop {
    MaxInsns,
    Halted,
    Breakpoint(u32),
    Unimplemented(u32, u32),
    /// a chip reset was requested (software, watchdog): `reboot()` and run again
    SwReset,
    /// `simcall` — Xtensa semihosting
    Simcall(u32),
    /// `ebreak` with no handler installed — a panic or an assert in a RISC-V guest
    Ebreak(u32),
    /// a breakpoint with a debugger attached (`Machine::attach_debugger`) that is no semihosting
    /// request: the core stands halted at it
    Debug(u32),
    /// the guest ended the run by semihosting (SYS_EXIT) with this status
    Exit(i32),
    /// `--watch`: a word changed value (addr, old, new)
    Watch(u32, u32, u32),
    Exceptions(u64),
    /// The model could not price an execution event. Its effects remain committed.
    CostModel { core: usize, pc: u32, reason: String },
    /// A timing configuration or lifecycle event was rejected.
    CostModelLifecycle { kind: LifecycleKind, reason: String },
}

/// Why `Machine::run_until_cycle` returned.
#[derive(Debug, emu_snap::Snap)]
pub enum RunUntil {
    /// device time is at (or, by the last instruction, just past) the target cycle
    Reached,
    /// the bus flagged a host event (`SocBus::take_host_event`): time stands at the instruction that caused it
    Yield,
    Stop(Stop),
}

/// A secondary core's state as its SoC registers say.
#[derive(Clone, Copy, PartialEq, Eq, Debug, emu_snap::Snap)]
pub enum CoreState { Running, Held, Reset }

pub trait Soc: 'static {
    type Core: Core + emu_snap::Snap;
    type Bus: SocBus + emu_snap::Snap;
    const NAME: &'static str;
    /// Flash offset for a separately supplied bootloader image.
    const BOOTLOADER_OFFSET: usize = 0;
    /// The mask ROM ELF's file name in espressif/esp-rom-elfs.
    const ROM_ELF: &'static str;
    /// CORE_n_DEBUG_MODE of each RISC-V core, where firmware sees whether a debugger is attached (bit 1,
    /// DEBUG_MODULE_ACTIVE), in the SoC's assist_debug_reg.h or bus_monitor_reg.h
    /// (https://github.com/espressif/esp-idf/blob/v5.5/components/soc/esp32c6/register/soc/assist_debug_reg.h#L735-L749).
    const DEBUG_MODE_REGS: &'static [u32] = &[];
    const CPU_HZ: u64;
    const CORES: usize;
    /// How far time jumps when every core sleeps (at most; deadlines and limits cut it).
    const IDLE_CHUNK: u64;
    /// Symbols, in order of preference, that start the ROM's RAM-initialiser table.
    const ROM_DATA_TABLE: &'static [&'static str];
    /// Symbols, in order of preference, that end it.
    const ROM_DATA_TABLE_END: &'static [&'static str] = &["_data_end"];
    /// Bytes per table entry: (dst_start, dst_end, rom_src[, 0]) — 16 on the S3 and C3, 12 on the C6.
    const ROM_DATA_TABLE_STRIDE: u32 = 16;
    /// RAM initialisers the firmware copies out of the ROM itself: (section, address of the ROM
    /// word that holds where in the ROM its image is). The ELF has the section but no
    /// program header placing its image in the ROM.
    const ROM_DATA_IMAGES: &'static [(&'static str, u32)] = &[];
    fn new_core(i: usize) -> Self::Core;
    /// Connect core-local state to resources owned by this machine's bus.
    fn new_core_with_bus(i: usize, _bus: &Self::Bus) -> Self::Core { Self::new_core(i) }
    /// Bring core `i` back to its reset state (after a chip reset or a release from reset).
    fn reset_core(core: &mut Self::Core, i: usize);
    /// Set a core up to start the app image at `entry` as the 2nd-stage bootloader would have.
    fn boot_core(core: &mut Self::Core, entry: u32);
    /// The interrupt input of every core, from the bus's current source state.
    fn irqs(bus: &Self::Bus, out: &mut [<Self::Core as Core>::Irq]);
    /// Optional function-entry substitutions, resolved from a guest ELF by the chip.
    fn function_hooks(_bus: &Self::Bus) -> &[u32] { &[] }
    fn function_hook(_core: &mut Self::Core, _bus: &mut Self::Bus) -> bool { false }
    fn core_state(_bus: &Self::Bus, _core: usize) -> CoreState { CoreState::Running }
}

/// Programmed GPIO state, not the resolved electrical level or peripheral-matrix output.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, emu_snap::Snap)]
#[non_exhaustive]
pub struct GpioState {
    pub output: bool,
    pub output_enable: bool,
    pub pull_up: bool,
    pub pull_down: bool,
}

impl GpioState {
    /// Construct a snapshot of the output latch, output enable and programmed pulls.
    pub const fn new(output: bool, output_enable: bool, pull_up: bool, pull_down: bool) -> Self {
        Self { output, output_enable, pull_up, pull_down }
    }
}

pub trait SocBus: Bus {
    fn enable_ble(&mut self, _elf: &crate::elf::Elf) -> Result<(), String> { Err("BLE is unsupported on this chip".into()) }
    fn enable_ble_full(&mut self, _observe: bool) -> Result<(), String> { Err("full BLE requires C3".into()) }
    fn ble_enabled(&self) -> bool { false }
    fn ble_pending_commands(&self) -> usize { 0 }
    fn ble_command(&mut self, _command: &str) -> Result<(), String> { Err("BLE is not enabled".into()) }
    /// Put a virtual access point (`--wifi`) and the network behind it, with `nat` to the host if
    /// given, on the air the chip's WiFi MAC hears, logging as the bus's debug flags say. They
    /// survive a guest reboot. A second call replaces them and restarts the link's queues, pacing
    /// and counts; the relay mode stays.
    /// The world's seed and epoch: the hardware random number generator draws from its
    /// `soc-rng` stream and the network behind the access point tells time from its epoch.
    /// Chips without either ignore it.
    fn set_world(&mut self, _clock: &world::Clock) {}
    /// A scenario command for the world the chip's radio is in (`world::wifi::Station::command`:
    /// positions, movement, walls, interference), at the bus's time; returns what it did.
    fn world_command(&mut self, _cmd: &str) -> Result<String, String> { Err("this chip has no radio in the world".into()) }
    fn attach_wifi(&mut self, _cfg: world::wifi::ApConfig, _nat: Option<world::net::nat::Nat>) -> Result<(), String> { Err("this chip has no WiFi".into()) }
    /// Select host Ethernet transport instead of the built-in virtual network. Off by default.
    /// Changing modes clears queued Ethernet frames; the selection survives chip reset.
    fn set_ethernet_relay(&mut self, _enabled: bool) -> Result<(), String> { Err("this chip has no Ethernet transport".into()) }
    /// Drain complete Ethernet frames without FCS, in transmit order. Empty outside relay mode.
    fn take_ethernet_frames(&mut self) -> Vec<Vec<u8>> { Vec::new() }
    /// Queue a 14..=1518-byte Ethernet frame without FCS. Requires relay mode and an AP.
    /// At most 64 frames may await delivery; a full queue returns an error without changing it.
    fn receive_ethernet_frame(&mut self, _frame: &[u8]) -> Result<(), String> { Err("this chip has no Ethernet transport".into()) }
    /// Emulated time, counted at `Soc::CPU_HZ` whatever the CPU clock is.
    fn cycles(&self) -> u64;
    /// Time (in `cycles` units) from the current device horizon to the next transition that may
    /// wake a core.
    fn next_deadline(&self) -> Option<u64> { None }
    /// Time until a device next does something by itself, without the bounds a bus puts on how long it
    /// defers device time: a scheduling round may end there, but not where time merely gets
    /// delivered, or its length would depend on when that last happened.
    fn next_event(&self) -> Option<u64> { self.next_deadline() }
    /// The CPU cycles that fit in `time` at the CPU clock the firmware selected, rounded up
    /// (`cpu_clock::CpuClock::cycles_in`). The cores and the scheduler count CPU cycles; `tick`
    /// turns them into time.
    fn cpu_cycles_in(&self, time: u64) -> u64 { time }
    /// Cores reset since `core_resets_taken`, a bit each. A reset bit that firmware sets and clears
    /// between two rounds shows in no `Soc::core_state`, yet the core starts again.
    fn core_resets(&self) -> u32 { 0 }
    fn core_resets_taken(&mut self) {}
    /// Core `i` starts after its reset: what of the core the bus holds (its CLIC) starts anew too.
    fn core_restarts(&mut self, _i: usize) {}
    fn irq_dirty(&mut self) -> &mut bool;
    /// Arm or disarm device-register deferral for a multi-quantum run (EX133); clears the flag.
    /// Whether `set_defer` is honoured; without it a multi-quantum run is never attempted.
    fn can_defer(&self) -> bool { false }
    fn set_defer(&mut self, on: bool) { let _ = on; }
    /// Whether the last dispatch stopped in front of a device-register access; clears it.
    fn take_deferred(&mut self) -> bool { false }
    /// Re-derive the interrupt lines after a device change; true if a core's input may differ.
    fn refresh_irq(&mut self) -> bool;
    /// Deliver deferred device time now (a bus that defers it).
    fn flush_ticks(&mut self) {}
    /// Something outside the chip may have changed what its devices see (a co-processor's
    /// host between its turns): a bus with lazy device time delivers it at the next round.
    fn touch_devices(&mut self) {}
    /// A device event the host must see at the instruction that caused it (a radio
    /// transmission starting): `Machine::run_until_cycle` stops its round there and returns
    /// `RunUntil::Yield`. Reading it clears it.
    fn take_host_event(&mut self) -> bool { false }
    fn misc(&mut self) -> &mut Misc;
    fn load_bytes(&mut self, addr: u32, data: &[u8]) -> Result<(), String>;
    fn write_flash(&mut self, offset: usize, data: &[u8]) -> Result<(), String>;
    /// Map and copy the app image at flash `app_off` as the bootloader would; returns the entry point.
    fn boot_app(&mut self, app_off: usize) -> Result<u32, String>;
    /// Chip reset: re-create the digital peripherals, keep what survives on silicon. Returns the cause.
    fn reboot(&mut self, mac: [u8; 6]) -> u32;
    fn sw_reset(&self) -> bool;
    /// The board's reset button: the chip resets with this cause at the next scheduling round,
    /// through the same path as a reset the firmware asked for.
    fn request_reset(&mut self, cause: u32);
    fn reset_cause(&self) -> u32;
    fn last_fault(&self) -> Option<(u32, bool)>;
    /// Console bytes since the last call: the USB port (USB-Serial/JTAG or the firmware's own USB
    /// serial port), UART0, UART1, UART2.
    fn console_take(&mut self) -> [Vec<u8>; 4];
    /// Bytes from the host into the console on the USB port: USB-Serial/JTAG, or a serial port
    /// the firmware presents through a USB device controller.
    fn serial_input(&mut self, data: &[u8]);
    /// Bytes from the host into UART `n`'s receive FIFO (a terminal on the chip's UART0 pins).
    fn uart_input(&mut self, n: usize, data: &[u8]);
    /// Release a host drive so the chip can resolve its pad pulls again.
    fn gpio_release_input(&mut self, _pin: u8) {}
    fn gpio_set_input(&mut self, pin: u8, level: bool);
    /// Drive an analog pad (script `adc` / `adcwave`); chips without an ADC model ignore it.
    fn analog_set(&mut self, _pin: u8, _src: esp_periph::AnalogSource) {}
    /// Set a post-attenuation 12-bit ADC input; false for unsupported pins or counts above 4095.
    fn adc_set_raw(&mut self, _pin: u8, _raw: u16) -> bool { false }
    /// Completed conversions for an ADC pad, or None for an unsupported pin. Generation wraps at u64::MAX.
    fn adc_observation(&self, _pin: u8) -> Option<esp_periph::AdcObservation> { None }
    /// Deliver host touch at the bus's current time horizon.
    fn touch_input(&mut self, x: u16, y: u16, down: bool) { self.board().touch(x, y, down); }
    fn gpio_input(&self) -> u64;
    /// GPIO latch, enable and IO_MUX pulls. None for an unavailable pin or unsupported chip.
    /// Pulls describe the programmed bits; they do not change the input level.
    fn gpio_state(&self, _pin: u8) -> Option<GpioState> { None }
    /// Averaged PWM at a GPIO-matrix output: frequency in Hz and high-time fraction scaled to 0..65535.
    /// `None` means no supported running PWM snapshot: unrouted, disabled, paused or unsupported.
    /// It does not mean a low pin; a paused timer can hold a level. Running 0/100% duty is `Some`.
    fn pwm_output(&self, _pin: u8) -> Option<(f64, u32)> { None }
    /// Start/stop recording GPIO edges (outputs as they reach the board, inputs as they are set).
    fn observe_gpio(&mut self, on: bool);
    /// (cycle, pin, level) edges recorded since the last call.
    fn take_gpio_events(&mut self) -> Vec<(u64, u8, bool)>;
    fn board(&mut self) -> &mut dyn BoardModel;
    /// A command for the board as the page sends it; what it changes on analog pads (keys on a
    /// resistor ladder) reaches the ADC.
    fn board_command(&mut self, cmd: &crate::json::Json) -> Result<(), String> {
        let r = self.board().host_command(cmd);
        self.sync_board_analog();
        r
    }
    /// The voltages the board puts on analog pads, applied to the ADC's inputs.
    fn sync_board_analog(&mut self) {
        for (pin, volts) in self.board_ref().analog_levels() { self.analog_set(pin, esp_periph::AnalogSource::Const(volts)); }
    }
    fn board_ref(&self) -> &dyn BoardModel;
    /// A pulse on the enable of the board's co-processor from outside the main chip, which is not
    /// told: what a brown-out or a watchdog does to it. The main chip's own drive of the enable
    /// stays as it is.
    fn reset_coprocessor(&mut self) -> Result<(), String> { Err("this device has no co-processor".into()) }
    /// The chip's own enable input, for a co-processor: held low, its lines to the main chip are
    /// dead.
    fn hold_in_reset(&mut self, _held: bool) {}
    /// The sound for the host's speaker since the last call: interleaved samples, sample rate,
    /// channels; `None` when nothing played. It is what the SoC's audio outputs (I2S, and a
    /// speaker on a pin where the chip models it) sent, after the parts on their lines made of
    /// it what reaches the speaker (`BoardModel::i2s_output`). The machine takes it
    /// (`audio::Speaker`).
    fn take_audio(&mut self) -> Option<(Vec<i16>, u32, u8)>;
    /// Mono samples from the host's microphone at `rate`, for whatever the board has listening.
    fn mic_input(&mut self, rate: u32, samples: &[i16]) { self.board().mic_input(rate, samples) }
    /// The flash array, for the host to save.
    fn flash_image(&self) -> &[u8] { &[] }
    /// WiFi state for the host UI: the members of a JSON object, without the braces.
    fn wifi_state(&self) -> String { String::new() }
    fn camera_frames(&self) -> u64 { 0 }
    /// Peripheral source numbers routed to CPU interrupt `line` of `core` (for the end-of-run report).
    fn irq_sources_of(&self, core: usize, line: u32) -> Vec<usize>;
    /// Apply the debug areas to the devices and to the bus's own logging.
    fn set_debug(&mut self, f: &crate::debug::DebugFlags);
    /// Resize the flash array (the JEDEC capacity follows).
    fn set_flash_size(&mut self, bytes: usize);
    /// Resize the PSRAM, on chips that have one.
    fn set_psram_size(&mut self, _bytes: usize) -> Result<(), String> { Err("this chip has no PSRAM".into()) }
    /// Which line mode the PSRAM die answers in, on chips that probe it (`esp_periph::PsramMode`).
    fn set_psram_mode(&mut self, _mode: esp_periph::PsramMode) {}
    /// The chip's strapping pins.
    fn straps(&self) -> &'static crate::straps::Straps { &crate::straps::Straps::NONE }
    /// The GPIO matrix, for what it says of its pads.
    fn pads(&mut self) -> Option<&mut esp_periph::Gpio> { None }
    /// Whether the last reset is to start the download mode whatever the pins said: software set
    /// FORCE_DOWNLOAD_BOOT, or the host on USB-Serial-JTAG the download flag.
    fn download_forced(&mut self) -> bool { false }
    /// The chip starts in the download mode: the watchdog that guards the boot from flash does not
    /// run ("During flash booting, the MWDT in timer group 0, as well as the RWDT, are automatically
    /// enabled", ESP32 TRM v5.9, 11.3.4, and the later chips' alike).
    fn stop_boot_watchdog(&mut self) {}
    /// UART `n`, for a host at the other end of its line.
    fn uart(&mut self, _n: usize) -> Option<&mut esp_periph::Uart> { None }
    /// Bytes that came over UART `n`'s line, each at its time: `uart_input` where that does not hold
    /// typed text back until the firmware reads.
    fn uart_line_input(&mut self, n: usize, data: &[u8]) { self.uart_input(n, data); }
    /// DTR and RTS as the host sets them on the chip's own USB serial port.
    fn usb_lines(&mut self, _dtr: bool, _rts: bool) {}
    /// Strapping pins as the ROM reads them.
    fn set_strap(&mut self, v: u32);
    /// The reset cause the ROM will report (to reproduce a real board's boot).
    fn set_reset_cause(&mut self, cause: u32);
    /// Chip-specific end-of-run statistics (audio, WiFi, crypto, DMA engines).
    fn report(&self) -> String { String::new() }
}
