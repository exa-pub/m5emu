//! Boards around the SoC. The SoC model emits generic events (GPIO edges, RMT symbol streams,
//! SPI bytes, LCD frames, camera requests); a `BoardModel` interprets them as the devices wired to
//! the pins and offers what the UI and the scripts need back.
use esp_periph::i2c::I2cDevice;

pub type VirtualCycle = u64;

#[derive(Clone, Copy, Debug, Eq, PartialEq, emu_snap::Snap)]
pub struct BoardEdge {
    pub cycle: VirtualCycle,
    pub pin: u8,
    pub level: bool,
}

/// Physical routes for a single-lane SPI transaction. Output masks allow mirrored routes.
/// `cs` contains asserted active-low hardware selects and low, enabled software GPIO selects.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, emu_snap::Snap)]
pub struct SpiPins {
    pub sclk: u64,
    pub mosi: u64,
    pub miso: Option<u8>,
    pub cs: u64,
}

/// One transaction of a general-purpose SPI master as it appears on the wires, phase by phase:
/// command and address, dummy clocks, then data. Bit strings are packed MSB first.
#[derive(Clone, Copy, Debug)]
pub struct SpiTransfer<'a> {
    pub host: u8,
    pub pins: SpiPins,
    /// command and address phases
    pub pre: &'a [u8],
    pub pre_bits: usize,
    /// clocks with nothing driven by the master, between the address and the data
    pub dummy_bits: usize,
    /// the data the master shifts out
    pub tx: &'a [u8],
    pub tx_bits: usize,
    /// bits the master samples: during `tx` when `full_duplex`, after it otherwise
    pub rx_bits: usize,
    pub full_duplex: bool,
    /// The controller keeps its chip select asserted after the transaction (CS_KEEP_ACTIVE):
    /// the next transaction continues the same selection. QSPI panels frame their commands
    /// by selection; esp_lcd sends the 32-bit header and the data as two transactions this way.
    pub cs_keep: bool,
}

/// The pins of a parallel (Intel 8080, "i80") LCD bus as the GPIO matrix routes the SoC's
/// signals: WR (the pixel clock), D/C and the chip select as output masks (`cs` only while the
/// controller asserts it, active low), and for each data signal D0..D15 the pin carrying it
/// (`u8::MAX`: none).
#[derive(Clone, Copy, Debug, Eq, PartialEq, emu_snap::Snap)]
pub struct I80Pins {
    pub wr: u64,
    pub dc: u64,
    pub cs: u64,
    pub data: [u8; 16],
}
impl Default for I80Pins { fn default() -> Self { I80Pins { wr: 0, dc: 0, cs: 0, data: [u8::MAX; 16] } } }
impl I80Pins {
    /// The bits a bus whose data lines are `lines` (its D0, D1, … pins) sees of `word`, the
    /// value on the SoC's data signals.
    pub fn on_lines(&self, word: u16, lines: &[u8]) -> u16 {
        let mut v = 0;
        for (j, &pin) in lines.iter().enumerate() {
            if let Some(k) = self.data.iter().position(|&p| p == pin && p != u8::MAX) { v |= ((word >> k) & 1) << j; }
        }
        v
    }
}

/// One phase of an i80 transaction: `words` strobed on WR, one per cycle, with D/C at `dc`.
#[derive(Clone, Copy, Debug)]
pub struct I80Phase<'a> {
    pub dc: bool,
    pub words: &'a [u16],
}

/// One transaction of the SoC's i80 LCD controller as it appears on the wires: the command,
/// then the data, with chip select held for all of it.
#[derive(Clone, Copy, Debug)]
pub struct I80Transfer<'a> {
    pub pins: I80Pins,
    /// data signals the controller drives: 8 or 16
    pub width: u8,
    pub phases: &'a [I80Phase<'a>],
}

pub use esp_periph::i2s::{I2sClock, I2sClockKind, I2sPins, I2sSide};

/// What a serial port of the board is wired to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SerialLink {
    /// a USB bridge chip on this UART of the SoC
    Uart(usize),
    /// the SoC's own USB: USB-Serial-JTAG, or the serial port of a USB stack that has the pins
    Usb,
}
/// A serial port the board shows a computer on one of its USB connectors.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SerialPort { pub id: String, pub link: SerialLink }

/// What a board does with the SoC's pin-level activity.
pub trait BoardModel: emu_snap::Snap {
    fn name(&self) -> &'static str;
    /// The rate the SoC's time (every `VirtualCycle` it passes) counts at, cycles a second: its
    /// `Soc::CPU_HZ`, whatever clock the firmware gives its CPU. The SoC says so when it takes
    /// the board (`attach_board_devices`), before any time passes.
    fn set_time_base(&mut self, _cycles_per_second: u64) {}
    /// GPIO output level changes, in order.
    fn gpio_changes(&mut self, _changes: &[(u8, bool)]) {}
    /// Output changes at the SoC bus cycle. The drive masks also expose output-enable
    /// transitions (including releasing a low pin), needed by open-drain pulse protocols.
    /// Called immediately after a GPIO output/enable write on chips with pin transport.
    fn gpio_output_at(&mut self, _cycle: VirtualCycle, changes: &[(u8, bool)], _enabled: u64, _output: u64) {
        if !changes.is_empty() { self.gpio_changes(changes); }
    }
    /// A completed RMT transmission, decoded to bits by the peripheral model, with the pin the
    /// GPIO matrix has that channel routed to. Drivers that take a fresh channel per refresh
    /// (the Arduino NeoPixel one does) make the channel meaningless; the pin names the strip.
    fn rmt_frame(&mut self, _pin: u8, _bits: &[bool]) {}
    /// Bytes a GP-SPI master (`host` = 2 or 3) shifted out on MOSI.
    fn spi_tx(&mut self, _host: u8, _data: &[u8]) {}
    /// One complete GP-SPI transaction. The default preserves transmit-only boards and models an
    /// unattached MISO line.
    fn spi_transfer(&mut self, host: u8, tx: &[u8], rx_len: usize) -> Vec<u8> {
        self.spi_tx(host, tx);
        vec![0xff; rx_len]
    }
    /// Opt in to physical SPI routes. Fixed boards avoid route decoding.
    fn uses_spi_pins(&self) -> bool { false }
    /// Pin-aware boards select their devices using these routes and return MISO bytes.
    /// The default preserves the controller-based callback.
    fn spi_transfer_pins(&mut self, host: u8, _pins: SpiPins, tx: &[u8], rx_len: usize) -> Vec<u8> {
        self.spi_transfer(host, tx, rx_len)
    }
    /// A complete transaction with its phases, for boards whose devices care about dummy
    /// clocks, bit counts or duplex (a display that is read back, an SD card). The default
    /// flattens it into the byte-level callback.
    fn spi_exchange(&mut self, t: &SpiTransfer) -> Vec<u8> {
        let mut tx = t.pre[..t.pre_bits.div_ceil(8).min(t.pre.len())].to_vec();
        tx.extend_from_slice(&t.tx[..t.tx_bits.div_ceil(8).min(t.tx.len())]);
        self.spi_transfer_pins(t.host, t.pins, &tx, t.rx_bits.div_ceil(8))
    }
    /// A transaction of the SoC's parallel (i80) LCD controller.
    fn i80_transfer(&mut self, _t: &I80Transfer) {}
    /// Words the parallel LCD controller streams without end (its data phase on a circular DMA
    /// chain, a HUB75 panel's bit planes): `words` on the data signals, one per WR cycle, in the
    /// order sent, the last one at `cycle`. Delivered only while `lcd_stream_wanted` says so.
    fn lcd_stream(&mut self, _cycle: VirtualCycle, _pins: &I80Pins, _words: &[u16]) {}
    /// Whether something on the board samples the stream at `cycle`; when not, the SoC moves its
    /// DMA on without reading the words.
    fn lcd_stream_wanted(&mut self, _cycle: VirtualCycle) -> bool { false }
    /// A control message from the host (web UI, API) for what only this board has: its power
    /// supply, sensors, storage. The message is an object with a `t` member naming the action.
    fn host_command(&mut self, _cmd: &crate::json::Json) -> Result<(), String> { Err("this board takes no commands".into()) }
    /// A binary payload from the host for the board (`kind` says what: a storage card image).
    fn host_blob(&mut self, kind: &str, _data: Vec<u8>) -> Result<(), String> { Err(format!("this board takes no {kind}")) }
    /// A binary payload for the host (`kind` as above), if the board has one.
    fn host_blob_get(&mut self, _kind: &str) -> Option<Vec<u8>> { None }
    /// What the device is, for the host to draw and to lay its controls out: a JSON object
    /// (size and colour of the body, where the screen and the keys are, which parts it has).
    /// Sent once, when a page connects. Empty when the board does not describe itself.
    fn host_info(&self) -> String { String::new() }
    /// A pin that carries a PWM signal now carries another one, or none: (frequency in Hz,
    /// fraction of the period the pin is high).
    fn pwm_changed(&mut self, _pin: u8, _signal: Option<(f64, f64)>) {}
    /// Sound from the host's microphone: mono samples at `rate`, for whatever on the board listens.
    fn mic_input(&mut self, _rate: u32, _samples: &[i16]) {}
    /// The run's seed and epoch, before it starts, for what the board's parts draw at random.
    fn set_world(&mut self, _clock: &world::Clock) {}
    /// Before an I2S transfer (`i2s_input`, `i2s_output`): the mode of the side that moves the
    /// data and the I2S clocks on the pins, so that each part hears only what its clock pins
    /// let it. A SoC that never calls it leaves every part taken as clocked.
    fn i2s_pins(&mut self, _pins: &I2sPins) {}
    /// What drives the SoC's I2S data input `pin`: `frames` frames of `slots` interleaved
    /// samples at `rate`, the SoC's clocks. `None` when nothing drives the pin (it reads zeros).
    fn i2s_input(&mut self, _pin: u8, _rate: u32, _slots: u8, _frames: usize) -> Option<Vec<i16>> { None }
    /// The slot width of the TDM frame the part on I2S data input `pin` sends, when it sends one
    /// (several slots in each word-select period): a SoC without a TDM receiver takes such a frame
    /// as wider words. `None` for a standard frame or nothing on the pin.
    fn i2s_input_tdm_bits(&self, _pin: u8) -> Option<u8> { None }
    /// Samples the SoC sends on its audio output `pin` (interleaved, `channels` a frame): an I2S
    /// data output's slots, the PCM a PDM output carries, or the sound the SoC makes on the
    /// board's speaker pin (`speaker_pin`). Whatever is on the pin turns them into what reaches
    /// the speaker, in place. Untouched when nothing modelled is there.
    fn i2s_output(&mut self, _pin: u8, _rate: u32, _channels: u8, _samples: &mut [i16]) {}
    /// The pin a speaker or buzzer hangs on, when the board makes sound from a pin (PWM, the
    /// level software drives, or the ESP32's DAC) rather than from a digital audio interface.
    /// The SoC turns what it drives there into audio samples (`pinaudio::PinSpeaker`).
    fn speaker_pin(&self) -> Option<u8> { None }
    /// Board state for the host: the members of a JSON object, without the braces.
    fn host_state(&self) -> String { String::new() }
    /// False while the board's supply is off and the chip is not running.
    fn powered(&self) -> bool { true }
    /// The serial ports on the board's USB connectors.
    fn serial_ports(&self) -> Vec<SerialPort> { Vec::new() }
    /// The computer set DTR and RTS (true: asserted) of bridge port `port` (its place in
    /// `serial_ports`); `boot` is the pad of the SoC's BOOT strap, where the board's auto-reset
    /// circuit has one of its transistors. True while the circuit holds EN low.
    fn serial_lines(&mut self, _port: usize, _dtr: bool, _rts: bool, _boot: Option<u8>) -> bool { false }
    /// Opt in to UART route decoding and receive polling. Cached by `attach_board_devices`.
    fn uses_uart_pins(&self) -> bool { false }
    /// A completed UART byte, with the routing and baud at the FIFO write. Console output is
    /// independent. Inverted signals and bit-level serial timing are not modelled here.
    fn uart_tx(&mut self, _cycle: VirtualCycle, _route: crate::uart::UartRoute, _byte: u8) {}
    /// Completed device-to-chip bytes to deliver at the next device tick. Pin numbers name
    /// chip GPIOs. The callback receives the current bus cycle for pacing. Unrouted input is dropped; a baud mismatch raises UART FRM_ERR.
    fn uart_rx(&mut self, _cycle: VirtualCycle) -> Vec<crate::uart::UartInput> { Vec::new() }
    /// The networks the board's own parts reach (a cellular modem's operator network), for the
    /// emulator to give a way out to the host's network.
    fn networks(&mut self, _f: &mut dyn FnMut(&mut world::net::VirtualNet)) {}
    fn gpio_events(&self) -> u64 { 0 }
    /// Devices on the I2C buses: (bus, 7-bit address, device).
    fn i2c_devices(&mut self) -> Vec<(u8, u8, Box<dyn I2cDevice>)> { Vec::new() }
    /// Give the board's camera a picture to look at (RGB888).
    fn set_camera_picture(&mut self, _p: crate::picture::Picture) -> Result<(), &'static str> { Err("no camera on this board") }
    /// Next camera frame as the sensor would put it on the DVP bus (YUYV), with its size. None = no camera / nothing to show.
    fn camera_frame(&mut self) -> Option<(u32, u32, std::sync::Arc<Vec<u8>>)> { None }
    /// Small RGB preview of what the camera is looking at (for the UI), if a picture is loaded.
    fn camera_preview(&self, _w: u32, _h: u32) -> Option<Vec<u8>> { None }
    /// The SoC pins the camera drives its DVP port on, where the board says (None: the frames
    /// reach the SoC's camera interface however its pins are routed).
    fn camera_dvp(&self) -> Option<DvpPins> { None }
    /// A complete frame from the LCD_CAM RGB interface (RGB565 little-endian, `w`x`h`).
    fn lcd_frame(&mut self, _w: u32, _h: u32, _rgb565: &[u8]) {}
    /// A packet from the SoC's MIPI-DSI host: its data type and payload (the two parameter bytes
    /// of a short packet). A read request returns the panel's answer, `read_len` bytes at most.
    fn dsi_packet(&mut self, _data_type: u8, _payload: &[u8], _read_len: usize) -> Vec<u8> { Vec::new() }
    /// Memory cards in sockets the SoC's SD host can reach: the pins each sits on, and the card
    /// as the host sees it. Asked whenever the chip's peripherals are made anew (power-on, reset):
    /// the sockets and their cards are the board's and outlive both.
    fn sd_cards(&self) -> Vec<(esp_periph::sdmmc::SdPins, Box<dyn esp_periph::sdmmc::SdCard + Send>)> { Vec::new() }
    /// A USB device on the SoC's USB pins (D+ and D-), where the board has one there rather than
    /// a connector for a computer's cable: its OTG controller in host mode finds it. Asked, like
    /// the cards, whenever the chip's peripherals are made anew; the device is the board's.
    fn usb_device(&self) -> Option<Box<dyn esp_periph::UsbPort + Send>> { None }
    /// A second chip with its own firmware on the board (a Wi-Fi co-processor), and how it is wired.
    fn coprocessor(&self) -> Option<crate::coproc::CoprocessorWiring> { None }
    /// The level of the co-processor's enable where the board drives it rather than a pin of
    /// the main chip (`coproc::BOARD_ENABLE`): an IO expander's output. `None` when it does not.
    fn coprocessor_enable(&self) -> Option<bool> { None }
    /// The board's display for the UI/PNG: (width, height, RGB565 pixels, change counter).
    fn display(&self) -> Option<(u32, u32, Vec<u16>, u64)> { None }
    /// Completed display frames (for the UI's statistics line).
    fn display_frames(&self) -> u64 { 0 }
    /// Cheap change counter of the display (`display().3` without building the frame).
    fn display_version(&self) -> u64 { 0 }
    /// Prefer waiting one push interval for a quiet pixel stream. The UI still publishes on
    /// the next opportunity during continuous changes so animation cannot starve.
    fn display_quiet_push(&self) -> bool { false }
    /// Page pushes (display, audio, input poll) per emulated second. A panel that is drawn on
    /// interactively wants more than the default; one that rescans a large frame does not.
    fn display_push_hz(&self) -> u64 { 50 }
    /// Opt in to interactive host publication before execution. Returns false if unsupported.
    fn set_smooth_display(&mut self, _on: bool) -> bool { false }
    /// Select a scripted IMU motion (0 = still) before execution. Returns false if unsupported.
    fn set_imu_motion(&mut self, _mode: u32) -> bool { false }
    /// The scripted IMU motion selected by `set_imu_motion` (0 when unsupported).
    fn imu_motion(&self) -> u32 { 0 }
    /// Raw display memory for a debug PNG: (pixels, columns, rows).
    fn gram(&self) -> Option<(Vec<u16>, usize, usize)> { None }
    /// LED ring / strip: colours and a change counter.
    fn leds(&self) -> Option<(&[[u8; 3]], u64)> { None }
    /// Addressable LED modules besides `leds()`, each with the port it sits in and a change
    /// counter: (id, colours, updates). The UI draws one square grid per entry.
    fn led_grids(&self) -> Vec<(&'static str, &[[u8; 3]], u64)> { Vec::new() }
    /// Touch input from the UI (panel coordinates).
    fn touch(&mut self, _x: u16, _y: u16, _down: bool) {}
    /// Touch input observed at a specific bus horizon. Untimed boards use the ordinary input path.
    fn touch_at(&mut self, _cycle: VirtualCycle, x: u16, y: u16, down: bool) { self.touch(x, y, down); }
    /// Current board-driven GPIO input levels, used to reconnect a persistent board after reset.
    fn input_levels(&self) -> Vec<(u8, bool)> { Vec::new() }
    /// Voltages the board puts on analog pads (keys on a resistor ladder): (GPIO, volts).
    fn analog_levels(&self) -> Vec<(u8, f32)> { Vec::new() }
    /// Those a chip of the board drives (a DAC's output) that changed since the last call.
    fn analog_changes(&mut self) -> Vec<(u8, f32)> { Vec::new() }
    /// The pins resistors on the board pull up (the lines of an I2C bus) and down, as masks:
    /// they read so while nothing drives them, whatever pull the pad has.
    fn board_pulls(&self) -> (u64, u64) { (0, 0) }
    /// The wires of the board from SoC pin to SoC pin, each as the mask of the pins it connects.
    fn board_wires(&self) -> Vec<u64> { Vec::new() }
    /// Whether GPIO edge polling is needed. Cached by `attach_board_devices`.
    fn uses_gpio_edges(&self) -> bool { true }
    /// Use instruction-sized, unmodeled quanta for GPIO pulse decoding, overriding timing models.
    fn uses_gpio_waveform(&self) -> bool { false }
    /// Earliest autonomous transition strictly after the board's current cycle.
    fn next_deadline(&self) -> Option<VirtualCycle> { None }
    /// Advance monotonically through every board transition due by `cycle`.
    fn advance_to(&mut self, _cycle: VirtualCycle) {}
    /// Host GPIO drives to release after advancing the board.
    fn released_inputs(&mut self) -> Vec<u8> { Vec::new() }
    /// GPIO edges due by the last advance, including synchronous output responses.
    /// GPIO reads drain these even without elapsed cycles; retain future edges until due.
    fn take_edges(&mut self) -> Vec<BoardEdge> { Vec::new() }
    /// A pin by the name scripts and the UI use (`btn1`, `sw`, ...).
    fn named_pin(&self, _name: &str) -> Option<u8> { None }
    /// The rotary encoder's (CLK, DT) pins, if there is one.
    fn encoder(&self) -> Option<(u8, u8)> { None }
    /// Lines for the end-of-run report.
    fn report(&self) -> String { String::new() }
    /// The parts of the board the run reached that the board counts itself, by model type or
    /// panel name, with how much reached them (`m5emu --coverage`; `esp_periph::audit` has the rest).
    fn coverage(&self) -> Vec<(String, u64)> { Vec::new() }
}
emu_snap::snap_dyn!(dyn BoardModel, dyn BoardModel + Send);

/// The PWM signals a SoC's pins carry, as last told to the board: each SoC asks its LEDC and
/// MCPWM models (`Soc::pwm_output`) after something that can change them, and the board hears
/// of every pin whose signal changed through `BoardModel::pwm_changed`; so does the board's
/// speaker on a pin (`speaker`, which the SoC also tells of software's levels on the pin).
#[derive(emu_snap::Snap)]
pub struct PwmPins { last: Vec<Option<(f64, u32)>>, latched: u64, pub speaker: crate::pinaudio::PinSpeaker }
impl PwmPins {
    /// `pins` pins, on a SoC whose cycles count `cpu_hz` a second.
    pub fn new(pins: u8, cpu_hz: u64) -> Self { PwmPins { last: vec![None; pins as usize], latched: 0, speaker: crate::pinaudio::PinSpeaker::new(cpu_hz) } }
    /// Ask `output` (frequency, high time scaled to 0..65535) for every pin and tell the board
    /// of the changes at cycle `now`, the high time as a fraction.
    pub fn deliver(&mut self, now: u64, board: &mut dyn BoardModel, output: impl Fn(u8) -> Option<(f64, u32)>) {
        for (pin, last) in self.last.iter_mut().enumerate() {
            let signal = output(pin as u8);
            if signal != *last {
                *last = signal;
                let signal = signal.map(|(hz, duty)| (hz, duty as f64 / 65535.0));
                self.speaker.pwm(now, pin as u8, signal);
                board.pwm_changed(pin as u8, signal);
            }
        }
    }
    /// `deliver` when a PWM unit's counter of latched duty updates moved since the last call.
    pub fn deliver_if_latched(&mut self, latched: u64, now: u64, board: &mut dyn BoardModel, output: impl Fn(u8) -> Option<(f64, u32)>) {
        if latched != self.latched { self.latched = latched; self.deliver(now, board, output); }
    }
}

pub type Board = Box<dyn BoardModel>;

/// A bare module: nothing on the pins, console only.
#[derive(emu_snap::Snap)]
pub struct NoBoard;
impl BoardModel for NoBoard {
    fn name(&self) -> &'static str { "none" }
    fn uses_gpio_edges(&self) -> bool { false }
}

/// A camera's DVP port on the SoC's pins: the pixel clock, frame sync, line valid and D0..D7 (the
/// sensor's eight upper bits, as esp32-camera numbers them).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DvpPins { pub pclk: u8, pub vsync: u8, pub href: u8, pub data: [u8; 8] }
