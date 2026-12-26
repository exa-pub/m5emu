//! What boards are assembled with. A device is not a type of its own here: it is a `Board`
//! put together from buses with chips on named pins (`I2cBus`, `SpiBus`), keys, LED strips, a
//! description of what it looks like (`DeviceInfo`), and one piece of code that is really its
//! own — its `Wiring`, which says how the power chip's outputs and the SoC's pins become the
//! supply, reset and backlight of the parts. Everything else (following the pins, answering
//! the buses, the host protocol, the state the web page shows) is shared.
//!
//! Adding a device: make a crate under `devices/`, build a `Board` in a function, describe it,
//! and list it in the emulator's registry. See `devices/README.md`.
pub mod audio_clock;
pub mod battery;
pub mod camera;
pub mod data;
pub mod i2c;
pub mod info;
pub mod probe;
pub mod softi2c;
pub mod spi;

pub use battery::Battery;
pub use camera::CameraPort;
pub use i2c::{power_gate, I2cBus, PowerGate};
pub use info::*;
pub use spi::{Alive, SpiBus, SpiSlave, NO_PIN};

use chips::display::{self as panel, Display};
use chips::io_expander::IoExpander;
use chips::power::PowerChip;
use chips::storage::sdcard::{self, SdCard};
use chips::led::sk6812::Strip;
use chips::audio::{Air, AudioIn, AudioOut, Mic};
use chips::motion::Magnetometer;
use chips::{CameraSensor, Environment, EnvironmentSensor, Light, LightSensor, Motion, MotionSensor, RealTimeClock, TouchPanel};
use esp_periph::i2c::I2cDevice;
use esp_soc::board::{BoardEdge, BoardModel, SerialLink, SerialPort, SpiTransfer, VirtualCycle};
use esp_soc::json::Json;
use std::sync::{Arc, Mutex};

pub type Shared<T> = Arc<Mutex<T>>;
pub fn shared<T>(value: T) -> Shared<T> { Arc::new(Mutex::new(value)) }
/// A chip's state as a snapshot saves and loads it (`Board::with_cold_start`).
pub type ChipState = Box<dyn Fn(&mut emu_snap::Snapper)>;
/// A part that comes back from a loss of supply as it was made: its state then, which is
/// configuration, and the gate of its own supply, where a switch is before it.
#[derive(emu_snap::Snap)]
struct ColdPart { #[snap(skip)] state: ChipState, #[snap(skip)] made: Vec<u8>, #[snap(skip)] gate: Option<PowerGate>, supplied: bool }
impl ColdPart {
    fn lose(&self) {
        let mut s = emu_snap::Snapper::loader(self.made.clone());
        (self.state)(&mut s);
        s.finish().expect("a chip's state loads");
    }
}
/// A card socket: the card in it, if any. The SPI bus and the SoC's SD host on the same pins
/// reach the same card.
pub type CardSlot = Shared<Option<SdCard>>;
pub use esp_periph::sdmmc::{SdPins, NC};

/// A socket's card as the SoC's SD host sees it on CMD and DAT (SD mode), while the board
/// supplies it.
#[derive(emu_snap::Snap)]
struct SdHostCard { slot: CardSlot, power: Arc<std::sync::atomic::AtomicBool>, four_lines: bool }
impl SdHostCard {
    fn powered(&self) -> bool { self.power.load(std::sync::atomic::Ordering::Relaxed) }
}
impl esp_periph::sdmmc::SdCard for SdHostCard {
    fn command(&mut self, index: u8, arg: u32) -> Option<esp_periph::sdmmc::Response> {
        if !self.powered() { return None; }
        self.slot.lock().unwrap().as_mut()?.sd_command(index, arg)
    }
    fn read_data(&mut self, len: usize) -> Vec<u8> { self.slot.lock().unwrap().as_mut().map_or_else(|| vec![0xff; len], |c| c.sd_read_data(len)) }
    fn write_data(&mut self, data: &[u8]) { if let Some(c) = self.slot.lock().unwrap().as_mut() { c.sd_write_data(data); } }
    fn present(&self) -> bool { self.slot.lock().unwrap().is_some() }
    fn data_width(&self) -> Option<u8> {
        let w = self.slot.lock().unwrap().as_ref().map_or(1, |c| c.bus_width());
        Some(if w == 1 || self.four_lines { w } else { 0 })
    }
}

/// The rate a board counts the SoC's cycles at until the SoC that takes it says its own
/// (`BoardModel::set_time_base`): only a board no SoC runs, as in a board's tests, keeps it.
pub const UNTOLD_CYCLES_PER_SECOND: u64 = 240_000_000;
/// The parts that keep time (power chip, clock, sensors, touch scans) act at the whole multiples
/// of this, whatever steps the SoC's time comes in, so that what they do does not depend on how
/// often a SoC looks at its board.
pub const SLOW_PARTS_STEP_NS: u64 = 1_000_000;

/// The SoC's pins as the board sees them: which are driven as plain outputs and to what, and
/// which carry a PWM signal.
#[derive(Clone, emu_snap::Snap)]
pub struct Lines { pub out_enable: u64, pub out_level: u64, pub pwm: [Option<(f64, f64)>; 64] }
impl Default for Lines { fn default() -> Self { Lines { out_enable: 0, out_level: 0, pwm: [None; 64] } } }
impl Lines {
    /// The level the SoC drives `pin` to; `None` while it does not drive it.
    pub fn driven(&self, pin: u8) -> Option<bool> { (self.out_enable & (1u64 << pin) != 0).then_some(self.out_level & (1u64 << pin) != 0) }
    /// The level a logic input on `pin` sees: the level the SoC drives it to, or, while it carries
    /// a PWM signal, the level the signal has most of the period (high while the duty is above
    /// one half, as `chips::power::Out::Duty` reads); `None` while it is not driven. An enable,
    /// reset or latch reads this; a lamp's brightness, a dimmer, a load reads `average`.
    pub fn level(&self, pin: u8) -> Option<bool> {
        match self.pwm.get(pin as usize).copied().flatten() { Some((_, duty)) => Some(duty > 0.5), None => self.driven(pin) }
    }
    /// The average level of a pin, 0..1: the duty of its PWM signal, or its static level;
    /// `idle` while nothing drives it.
    pub fn average(&self, pin: u8, idle: f64) -> f64 {
        match (self.pwm.get(pin as usize).copied().flatten(), self.driven(pin)) {
            (Some((_, duty)), _) => duty,
            (None, Some(level)) => level as u8 as f64,
            (None, None) => idle,
        }
    }
}

/// What the parts of the board get: supply, reset, light.
#[derive(Clone, Debug, PartialEq, emu_snap::Snap)]
pub struct Rails {
    /// the board's supply is up (the SoC runs)
    pub powered: bool,
    pub panel_power: bool,
    pub panel_reset: bool,
    pub card_power: bool,
    pub touch_reset: bool,
    /// the parts on I2S data inputs (microphone ADCs) and outputs (amplifiers) are supplied and
    /// out of reset
    pub audio_in_power: bool,
    pub audio_out_power: bool,
    /// the analog supply of those parts where it is another: without it they are silent, and keep
    /// their registers
    pub audio_in_analog: bool,
    pub audio_out_analog: bool,
    /// backlight luminance, 0..1
    pub backlight: f64,
    /// what else the board shows or does, by name, 0..1: `led`, `vibration`, `speaker`, ...
    pub outputs: Vec<(&'static str, f64)>,
}
impl Default for Rails {
    fn default() -> Self { Rails { powered: true, panel_power: true, panel_reset: false, card_power: true, touch_reset: false, audio_in_power: true, audio_out_power: true, audio_in_analog: true, audio_out_analog: true, backlight: 0.0, outputs: Vec::new() } }
}

/// The part of a device that is its own: how the outputs of its power chip and of the SoC's
/// pins reach the parts. A device holds handles on the chips it needs to ask.
pub trait Wiring: emu_snap::Snap {
    fn rails(&self, lines: &Lines) -> Rails;
    /// What the board draws from the system rail, mA, for the power chip's fuel model.
    fn load_ma(&self, rails: &Rails) -> f64 { 70.0 + 85.0 * rails.backlight }
    /// Called as time passes (`now` in ns), for parts only this device has.
    fn advance(&mut self, _now: u64, _rails: &Rails) {}
    /// The SoC pins whose level or PWM signal `rails` and `inputs` depend on, as a mask. Changes
    /// of other pins do not ask the wiring again — which matters, because firmware toggles pins
    /// millions of times a second when it bit-bangs a bus.
    fn watched_pins(&self) -> u64 { u64::MAX }
    /// Levels the board puts on input pins besides what the shared parts drive. `panel` is the
    /// display fitted, for boards where it can be told by a pin. A pin left out is not driven by
    /// the board: it reads what the pad's pulls make it.
    fn inputs(&self, _rails: &Rails, _panel: Option<&chips::display::PanelSpec>) -> Vec<(u8, bool)> { Vec::new() }
    /// The voltages chips of the board put on analog pads: (pin, V).
    fn analog(&self) -> Vec<(u8, f32)> { Vec::new() }
    /// The camera's PWDN (active high) and RESETB (asserted = `true`) where something besides
    /// SoC pins drives them — an IO expander's output, a power chip's rail: `(power_down, reset)`,
    /// or'ed with what the pins given to `Board::with_camera` say.
    fn camera_lines(&self, _rails: &Rails) -> Option<(bool, bool)> { None }
    /// The parts on the SoC's UARTs (`Board::with_uart`: a cellular modem) are supplied, while
    /// the board is.
    fn uart_power(&self, _rails: &Rails) -> bool { true }
    /// A key of the look that is not between a pin and ground but goes into the board's own
    /// logic (a flip-flop a mute key toggles): the wiring takes it and returns true. What it
    /// changes reaches the parts through `rails` and `inputs`, which are asked again.
    fn key(&mut self, _id: &str, _down: bool) -> bool { false }
    /// Lines of the buses that something besides the SoC drives — an IO expander's output used
    /// as a chip select — numbered from `EXT_PIN` up, with their levels now. The buses see their
    /// changes as they see a SoC pin's.
    fn ext_lines(&self) -> Vec<(u8, bool)> { Vec::new() }
    /// The co-processor's enable where something besides a SoC pin drives it — an IO
    /// expander's output (`esp_soc::coproc::BOARD_ENABLE` in the board's `CoprocessorWiring`).
    fn coprocessor_enable(&self) -> bool { true }
    /// For tests of a board built from data: hold the named line of its wiring asserted
    /// (`Some(true)`), released (`Some(false)`) or let it follow its source again (`None`).
    /// False when the wiring has no line of that name.
    fn force_line(&mut self, _name: &str, _asserted: Option<bool>) -> bool { false }
}
emu_snap::snap_dyn!(dyn Wiring, dyn Wiring + Send);
/// The first number of a line driven by something besides the SoC (`Wiring::ext_lines`): an
/// SPI slave's select at `EXT_PIN + n` follows that line instead of a pin of the SoC.
pub const EXT_PIN: u8 = 64;
/// For a board with nothing switched: everything is on while the supply is.
#[derive(emu_snap::Snap)]
pub struct AlwaysOn;
impl Wiring for AlwaysOn { fn rails(&self, _: &Lines) -> Rails { Rails { backlight: 1.0, ..Rails::default() } } }

#[derive(emu_snap::Snap)]
pub struct TouchPort { pub chip: Shared<dyn TouchPanel>, pub int_pin: Option<u8>, pub width: u16, pub height: u16, int_level: bool, mount: TouchMount }
/// How a touch panel is mounted over the display: its axes swapped and mirrored against the
/// display's (the flags drivers undo, as esp_lcd_touch's `swap_xy`, `mirror_x`, `mirror_y`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, emu_snap::Snap)]
pub struct TouchMount { pub swap_xy: bool, pub mirror_x: bool, pub mirror_y: bool }
impl TouchPort {
    /// The panel's own coordinates of a touch at display pixel (`x`, `y`): esp_lcd_touch mirrors
    /// first and swaps after, so this swaps first and mirrors after.
    pub fn panel_point(&self, x: i64, y: i64) -> (u16, u16) {
        let (mut x, mut y) = if self.mount.swap_xy { (y, x) } else { (x, y) };
        x = x.clamp(0, self.width as i64 - 1);
        y = y.clamp(0, self.height as i64 - 1);
        if self.mount.mirror_x { x = self.width as i64 - 1 - x; }
        if self.mount.mirror_y { y = self.height as i64 - 1 - y; }
        (x as u16, y as u16)
    }
    /// The display pixel of a point the panel reports: `panel_point` undone.
    pub fn display_point(&self, x: u16, y: u16) -> (u16, u16) {
        let x = if self.mount.mirror_x { self.width.saturating_sub(1 + x) } else { x };
        let y = if self.mount.mirror_y { self.height.saturating_sub(1 + y) } else { y };
        if self.mount.swap_xy { (y, x) } else { (x, y) }
    }
}
/// A push key between a pin and ground: a pin of the SoC, or (`expander`) an input of an IO
/// expander, whose `pin` is then `NO_PIN`.
#[derive(emu_snap::Snap)]
pub struct Key { pub id: &'static str, pub pin: u8, pub down: bool, pub expander: Option<(Shared<dyn IoExpander>, u8)> }
#[derive(emu_snap::Snap)]
pub struct StripPort { pub id: &'static str, pub pin: u8, pub strip: Strip }
/// A rotary encoder: two contacts to ground with pull-ups, CLK (A) and DT (B), both open at a
/// detent. A step clockwise closes CLK first and goes through a full quadrature cycle (CLK low,
/// DT low, CLK high, DT high), as the script's `knob` command does; counter-clockwise DT leads.
/// The page's turns are queued and played one transition every `ENCODER_PHASE_NS`.
#[derive(emu_snap::Snap)]
pub struct EncoderPort { pub id: &'static str, pub clk: u8, pub dt: u8, levels: (bool, bool), pending: std::collections::VecDeque<(u8, bool)>, next_ns: u64 }
/// How long each quadrature phase of a turn from the page lasts: a quick hand, 2 ms.
pub const ENCODER_PHASE_NS: u64 = 2_000_000;
/// A part on an I2S data line of the SoC, and the frames (samples on an output) it handled.
#[derive(emu_snap::Snap)]
pub struct AudioPort<T: ?Sized> {
    pub pin: u8, pub chip: Shared<T>, pub frames: u64, pub peak: u16,
    /// the pins it takes its clocks from (`with_audio_clock`): configuration, not state
    #[snap(skip)]
    pub clock: audio_clock::PortClock,
}
fn peak(samples: &[i16]) -> u16 { samples.iter().map(|s| s.unsigned_abs()).max().unwrap_or(0) }
fn level(peak: u16) -> String { if peak == 0 { "silent".into() } else { format!("peak {:.1} dBFS", 20.0 * (peak as f64 / 32768.0).log10()) } }

/// A microphone with a digital output and nothing to configure (a PDM microphone, which the
/// SoC's receiver filters into PCM), of the usual sensitivity and noise: every slot carries what
/// it hears.
#[derive(emu_snap::Snap)]
pub struct Microphone;
impl AudioIn for Microphone {
    fn capture(&mut self, air: &mut Air, rate: u32, slots: u8, frames: usize) -> Option<Vec<i16>> {
        let slots = slots.max(1) as usize;
        let ear = Mic::DIGITAL.ear();
        Some(air.take(rate, frames).into_iter().flat_map(|s| std::iter::repeat_n(air.hear(s, &ear).round() as i16, slots)).collect())
    }
}

#[derive(emu_snap::Snap)]
pub struct Board {
    #[snap(skip)]
    pub info: &'static DeviceInfo,
    pub i2c: Vec<I2cBus>,
    pub spi: Vec<SpiBus>,
    pub pmic: Option<Shared<dyn PowerChip>>,
    pub rtc: Option<Shared<dyn RealTimeClock>>,
    pub imu: Option<Shared<dyn MotionSensor>>,
    /// temperature / humidity / pressure / gas, ambient light / proximity, magnetic field
    pub env: Option<Shared<dyn EnvironmentSensor>>,
    pub light: Option<Shared<dyn LightSensor>>,
    pub mag: Option<Shared<dyn Magnetometer>>,
    pub touch: Option<TouchPort>,
    /// a display that is not on an SPI bus of the board (an I2C OLED): the board shows it
    pub display_chip: Option<Shared<dyn Display>>,
    pub keys: Vec<Key>,
    /// keys on a resistor ladder to an analog pad: id, pin, the pad's voltage while held, held
    pub ladder_keys: Vec<(&'static str, u8, f32, bool)>,
    /// the voltage of a ladder's pad while no key is held: pin, volts
    pub ladders: Vec<(u8, f32)>,
    /// pads that read the cell's voltage through a divider: pin, the divider's ratio
    pub battery_pads: Vec<(u8, f32)>,
    /// keys of the touch controller (marked areas it reports as keys, not points): id, number
    pub touch_keys: Vec<(&'static str, usize)>,
    pub strips: Vec<StripPort>,
    /// chips that drive LED strings of their own: the index of the strip that shows them
    led_chips: Vec<(usize, Shared<dyn chips::led::LedArray + Send>)>,
    pub encoders: Vec<EncoderPort>,
    /// resistors on the board that pull a pin up (`true`) or down, besides the I2C buses'
    pub pulls: Vec<(u8, bool)>,
    /// wires between SoC pins (`BoardModel::board_wires`)
    wires: Vec<u64>,
    pub speaker_pin: Option<u8>,
    /// what listens on the SoC's I2S data inputs and what plays its outputs
    pub audio_in: Vec<AudioPort<dyn AudioIn>>,
    pub audio_out: Vec<AudioPort<dyn AudioOut>>,
    /// Echo references: (data input pin, data output pin, what the codec on the output played
    /// and the input has not taken yet)
    pub references: Vec<(u8, u8, std::collections::VecDeque<i16>)>,
    /// The audio chips on data lines: (the chip's address, a capture side, the pin), to find a
    /// chip that both plays and records (its internal loopback) while the board is built; not
    /// state, and a host address, which a snapshot must not hold
    #[snap(skip)]
    chip_sides: Vec<(usize, bool, u8)>,
    /// the sound the host's microphone hears
    pub air: Air,
    /// the I2S clocks on the pins as the SoC last reported them before a transfer
    /// (`BoardModel::i2s_pins`); none: every part is taken as clocked
    #[snap(skip)]
    i2s_pins: Option<esp_soc::board::I2sPins>,
    pub camera: Option<CameraPort>,
    /// lines of the board's buses that IO expander outputs drive (`with_expander_lines`): the
    /// expander, and (its pin, the line's number on the bus, the level last seen)
    expander_lines: Vec<(Shared<dyn chips::io_expander::IoExpander + Send>, Vec<(u8, u8, bool)>)>,
    /// how many I2C controllers the SoC has: every chip answers each of them (set by the
    /// emulator from the SoC before the board is attached)
    pub i2c_controllers: u8,
    /// the pad of the BOOT strap while a USB bridge's auto-reset circuit pulls it low
    #[snap(skip)]
    boot_low: Option<u8>,
    wiring: Box<dyn Wiring>,
    pub lines: Lines,
    pub rails: Rails,
    edges: Vec<BoardEdge>,
    released: Vec<u8>,
    extra_inputs: Vec<(u8, bool)>,
    /// what `analog_changes` last said
    analog: Vec<(u8, f32)>,
    cycle: u64,
    /// the SoC's cycles a second: what turns its cycles into board time (ns)
    cycles_per_second: u64,
    /// bumped when something the UI shows besides the pixels changed
    state_version: u64,
    gpio_events: u64,
    spi_transfers: u64,
    /// pins the wiring looks at
    watched: u64,
    /// board time (ns) the slow parts — power chip, clock, sensors — were last advanced to, a
    /// multiple of `SLOW_PARTS_STEP_NS`, and the SoC's cycle their next step is due at
    advanced_ns: u64,
    next_step: u64,
    /// the levels of the lines `Wiring::ext_lines` drives, as the buses last saw them
    ext_levels: Vec<(u8, bool)>,
    /// quarter turns clockwise from the controller's scan to the picture as the glass is mounted
    display_turns: u8,
    /// a second chip with its own firmware (a Wi-Fi co-processor) and its wiring
    coprocessor: Option<esp_soc::coproc::CoprocessorWiring>,
    /// card sockets on pins the SoC's SD host can drive
    sd_host: Vec<(SdPins, CardSlot)>,
    /// the sockets are supplied (`Rails::card_power`)
    card_power: Arc<std::sync::atomic::AtomicBool>,
    /// parts on the SoC's UARTs, and whether they are supplied (`Wiring::uart_power`)
    pub uarts: Vec<UartLink>,
    uart_powered: bool,
    /// a part on the SoC's USB pins (`with_usb`), supplied while the board is
    pub usb: Option<Shared<dyn chips::radio::UsbPart>>,
    /// a HUB75 LED matrix on the SoC's pins
    pub hub75: Option<Hub75Port>,
    /// the parts that lose their registers with their supply
    cold: Vec<ColdPart>,
    /// the model types of the parts held as trait objects, by the address of their handle: what
    /// the audit's coverage calls them (`BoardModel::coverage`)
    #[snap(skip)]
    part_types: Vec<(usize, &'static str)>,
}

/// A HUB75 LED matrix and the SoC pins its lines are on (`chips::display::hub75::line` order:
/// R1 G1 B1 R2 G2 B2, A..E, LAT, OE, CLK; `NO_PIN` for a line the board leaves unconnected). It
/// hears the LCD controller's stream when the GPIO matrix routes the LCD's data signals and WR
/// to those pins, and the pins' levels when the firmware drives them as GPIOs.
#[derive(emu_snap::Snap)]
pub struct Hub75Port {
    pub panel: Shared<chips::display::hub75::Hub75Panel>,
    pub pins: [u8; chips::display::hub75::line::COUNT],
    /// the lines' levels as the GPIO outputs last set them
    levels: u16,
}

/// The SoC's USB pins as its controller sees them: the part the board has there.
struct UsbWires(Shared<dyn chips::radio::UsbPart>, &'static str);
impl UsbWires {
    /// a transaction reached the part: the audit's coverage counts it
    fn noted(&self) -> &Shared<dyn chips::radio::UsbPart> { if esp_periph::audit::coverage() { esp_periph::audit::note_part(self.1, 1); } &self.0 }
}
impl esp_periph::UsbPort for UsbWires {
    fn attached(&self) -> bool { self.0.lock().unwrap().attached() }
    fn reset_begin(&mut self) { self.0.lock().unwrap().reset_begin() }
    fn reset_end(&mut self) { self.0.lock().unwrap().reset_end() }
    fn sof(&mut self, frame: u16) { self.0.lock().unwrap().sof(frame) }
    fn idle(&mut self) { self.0.lock().unwrap().idle() }
    fn setup(&mut self, addr: u8, p: [u8; 8]) -> esp_periph::Handshake { self.noted().lock().unwrap().setup(addr, p) }
    fn out(&mut self, addr: u8, ep: u8, d: &[u8]) -> esp_periph::Handshake { self.noted().lock().unwrap().out(addr, ep, d) }
    fn input(&mut self, addr: u8, ep: u8) -> Result<Vec<u8>, esp_periph::Handshake> { self.noted().lock().unwrap().input(addr, ep) }
    fn clock(&mut self, now_us: u64) { self.0.lock().unwrap().clock(now_us) }
}

/// A part on a UART of the SoC: the SoC's TX pin it hears, the SoC's RX pin it answers on.
#[derive(emu_snap::Snap)]
pub struct UartLink {
    pub soc_tx: u8,
    pub soc_rx: u8,
    pub part: Shared<dyn chips::radio::UartPart>,
    /// control lines between the part and SoC pins: (pin, the part's name for it, the part drives it)
    pub lines: Vec<(u8, &'static str, bool)>,
    /// what the part sent, in bytes
    pub sent: u64,
    pub heard: u64,
}

/// A `w` × `h` picture turned `n` quarter turns clockwise.
fn turned(w: u32, h: u32, frame: Vec<u16>, n: u8) -> (u32, u32, Vec<u16>) {
    let (wu, hu) = (w as usize, h as usize);
    match n % 4 {
        0 => (w, h, frame),
        2 => { let mut f = frame; f.reverse(); (w, h, f) }
        k => {
            // clockwise: the new row y is the old column, read from the bottom up
            let mut out = vec![0u16; frame.len()];
            for y in 0..wu { for x in 0..hu {
                let (ox, oy) = if k == 1 { (y, hu - 1 - x) } else { (wu - 1 - y, x) };
                out[y * hu + x] = frame[oy * wu + ox];
            } }
            (h, w, out)
        }
    }
}

fn flag(j: &Json, key: &str) -> Option<bool> {
    match j.get(key)? { Json::Bool(b) => Some(*b), Json::Int(i) => Some(*i != 0), Json::Str(s) => Some(s == "1" || s == "true"), _ => None }
}
fn vec3(j: &Json, key: &str) -> Option<[f32; 3]> {
    let a = j.get(key)?.as_arr()?;
    Some([a.first()?.as_f64()? as f32, a.get(1)?.as_f64()? as f32, a.get(2)?.as_f64()? as f32])
}

impl Board {
    /// The SoC's cycles a second, which board time counts in.
    pub fn cycles_per_second(&self) -> u64 { self.cycles_per_second }
    /// Board time (ns) at the SoC's `cycle`.
    fn ns(&self, cycle: u64) -> u64 { (cycle as u128 * 1_000_000_000 / self.cycles_per_second as u128) as u64 }
    /// The first SoC cycle at or after board time `ns`.
    fn cycle_at_ns(&self, ns: u64) -> u64 { (ns as u128 * self.cycles_per_second as u128).div_ceil(1_000_000_000) as u64 }
    pub fn new(info: &'static DeviceInfo, wiring: impl Wiring + 'static) -> Self { Self::with_wiring(info, Box::new(wiring)) }
    /// `new` with the wiring boxed.
    pub fn with_wiring(info: &'static DeviceInfo, wiring: Box<dyn Wiring>) -> Self {
        Board { info, i2c: Vec::new(), spi: Vec::new(), pmic: None, rtc: None, imu: None, env: None, light: None, mag: None, touch: None, display_chip: None, keys: Vec::new(), ladder_keys: Vec::new(), ladders: Vec::new(), battery_pads: Vec::new(), touch_keys: Vec::new(), strips: Vec::new(), led_chips: Vec::new(), encoders: Vec::new(), pulls: Vec::new(), wires: Vec::new(), speaker_pin: None, audio_in: Vec::new(), audio_out: Vec::new(), references: Vec::new(), chip_sides: Vec::new(), air: Air::default(), i2s_pins: None, camera: None, expander_lines: Vec::new(), i2c_controllers: 2,
                wiring, boot_low: None, lines: Lines::default(), rails: Rails::default(), edges: Vec::new(), released: Vec::new(), extra_inputs: Vec::new(), analog: Vec::new(),
                cycle: 0, cycles_per_second: UNTOLD_CYCLES_PER_SECOND, state_version: 0, gpio_events: 0, spi_transfers: 0, watched: u64::MAX, advanced_ns: 0, next_step: 0, ext_levels: Vec::new(), display_turns: 0, coprocessor: None,
                sd_host: Vec::new(), card_power: Arc::new(std::sync::atomic::AtomicBool::new(true)), uarts: Vec::new(), uart_powered: true, usb: None, hub75: None, cold: Vec::new(), part_types: Vec::new() }
    }
    /// Remember the model type of a part the board holds as a trait object.
    fn typed<T: ?Sized>(mut self, part: &Shared<T>, name: &'static str) -> Self {
        self.part_types.push((Arc::as_ptr(part) as *const () as usize, name));
        self
    }
    fn type_of<T: ?Sized>(&self, part: &Shared<T>) -> &'static str {
        let at = Arc::as_ptr(part) as *const () as usize;
        self.part_types.iter().find(|(p, _)| *p == at).map_or("?", |(_, n)| n)
    }
    // ---------------------------------------------------------------- assembly
    pub fn with_i2c(mut self, bus: I2cBus) -> Self { self.i2c.push(bus); self }
    pub fn with_spi(mut self, bus: SpiBus) -> Self { self.spi.push(bus); self }
    pub fn with_pmic<T: PowerChip + 'static>(mut self, chip: &Shared<T>) -> Self { let c: Shared<dyn PowerChip> = chip.clone(); self.pmic = Some(c); self }
    pub fn with_rtc<T: RealTimeClock + 'static>(mut self, chip: &Shared<T>) -> Self { let c: Shared<dyn RealTimeClock> = chip.clone(); self.rtc = Some(c); self }
    pub fn with_imu<T: MotionSensor + 'static>(mut self, chip: &Shared<T>) -> Self { let c: Shared<dyn MotionSensor> = chip.clone(); self.imu = Some(c); self }
    pub fn with_env<T: EnvironmentSensor + 'static>(mut self, chip: &Shared<T>) -> Self { let c: Shared<dyn EnvironmentSensor> = chip.clone(); self.env = Some(c); self }
    pub fn with_light<T: LightSensor + 'static>(mut self, chip: &Shared<T>) -> Self { let c: Shared<dyn LightSensor> = chip.clone(); self.light = Some(c); self }
    pub fn with_mag<T: Magnetometer + 'static>(mut self, chip: &Shared<T>) -> Self { let c: Shared<dyn Magnetometer> = chip.clone(); self.mag = Some(c); self }
    /// A touch controller whose panel is `width` × `height` in its own coordinates.
    pub fn with_touch<T: TouchPanel + 'static>(self, chip: &Shared<T>, int_pin: Option<u8>, width: u16, height: u16) -> Self {
        let c: Shared<dyn TouchPanel> = chip.clone();
        self.with_touch_shared(c, int_pin, width, height)
    }
    /// `with_touch` for a chip held as a trait object.
    pub fn with_touch_shared(mut self, chip: Shared<dyn TouchPanel>, int_pin: Option<u8>, width: u16, height: u16) -> Self {
        self.touch = Some(TouchPort { chip, int_pin, width, height, int_level: true, mount: TouchMount::default() });
        self
    }
    /// The touch panel (added before) sits swapped or mirrored against the display.
    pub fn touch_mounted(mut self, mount: TouchMount) -> Self {
        if let Some(t) = &mut self.touch { t.mount = mount; }
        self
    }
    /// A display reached some other way than through an SPI bus of the board (an OLED on I2C:
    /// put it on its bus too). It is the one the board shows.
    pub fn with_display<T: Display + 'static>(mut self, chip: &Shared<T>) -> Self { let c: Shared<dyn Display> = chip.clone(); self.display_chip = Some(c); self }
    /// A HUB75 LED matrix on `pins` (`Hub75Port`); it is the display the board shows.
    pub fn with_hub75(mut self, panel: &Shared<chips::display::hub75::Hub75Panel>, pins: [u8; chips::display::hub75::line::COUNT]) -> Self {
        let shown: Shared<dyn Display> = panel.clone();
        self.display_chip = Some(shown);
        self.hub75 = Some(Hub75Port { panel: panel.clone(), pins, levels: chips::display::hub75::line::OE });
        self
    }
    /// The glass is mounted `n` quarter turns clockwise from its controller's own scan (a
    /// portrait panel in a landscape device): the page shows the picture turned that way.
    pub fn with_display_turns(mut self, n: u8) -> Self { self.display_turns = n % 4; self }
    /// A card socket wired for SD mode: CLK, CMD and DAT0..3 on `pins` (`NC` where a data line
    /// is not wired, as on a board made for one data line). The SoC's SD host reaches the card in
    /// whichever slot its signals are routed to these pins; where DAT3 is wired, a SPI master
    /// reaches it too (CLK as SCLK, CMD as MOSI, DAT0 as MISO, DAT3 as CS), which puts it in SPI
    /// mode until it loses power.
    pub fn with_sd_card(mut self, pins: SdPins, card: Option<SdCard>) -> Self {
        let slot = shared(card);
        if pins.data[3] != NC && pins.data[0] != NC { self.spi.push(SpiBus::new(pins.clk, pins.cmd, Some(pins.data[0])).card_in(pins.data[3], &slot)); }
        self.sd_host.push((pins, slot));
        self
    }
    /// A co-processor chip with its own firmware: its enable on a GPIO, its SDIO slave in a slot.
    pub fn with_coprocessor(mut self, wiring: esp_soc::coproc::CoprocessorWiring) -> Self { self.coprocessor = Some(wiring); self }
    /// A resistor ladder on analog pad `pin` that rests at `idle` volts.
    pub fn with_ladder(mut self, pin: u8, idle: f32) -> Self { self.ladders.push((pin, idle)); self }
    /// An analog pad that reads the battery's terminal voltage through a resistor divider of
    /// `ratio` (the pad's share: 0.5 for two equal resistors). The cell is the power chip's
    /// (`with_pmic`, added before); a board whose charger has no model gets a `Battery`. The
    /// pad follows the cell as the page or a script changes it (and at start).
    pub fn with_battery_divider(mut self, pin: u8, ratio: f32) -> Self {
        if self.pmic.is_none() { let b: Shared<dyn PowerChip> = shared(Battery::default()); self.pmic = Some(b); }
        self.battery_pads.push((pin, ratio));
        self
    }
    /// A key on the ladder of `pin` that pulls the pad to `volts` while held.
    pub fn with_ladder_key(mut self, id: &'static str, pin: u8, volts: f32) -> Self { self.ladder_keys.push((id, pin, volts, false)); self }
    /// Key `n` of the touch controller, under the look's key `id` (a `touch` key without a
    /// `touch` point).
    pub fn with_touch_key(mut self, id: &'static str, n: usize) -> Self { self.touch_keys.push((id, n)); self }
    pub fn with_key(mut self, id: &'static str, pin: u8) -> Self { self.keys.push(Key { id, pin, down: false, expander: None }); self }
    /// A key between input `n` of an IO expander and ground (the wiring passes the expander's
    /// interrupt on, where it reaches the SoC).
    pub fn with_expander_key<T: IoExpander + 'static>(mut self, id: &'static str, expander: &Shared<T>, n: u8) -> Self {
        let e: Shared<dyn IoExpander> = expander.clone();
        e.lock().unwrap().set_input(n, true);
        self.keys.push(Key { id, pin: NO_PIN, down: false, expander: Some((e, n)) });
        self
    }
    pub fn with_strip(mut self, id: &'static str, pin: u8, leds: usize) -> Self { self.strips.push(StripPort { id, pin, strip: Strip::new(leds) }); self }
    /// An LED string a chip drives (`LedArray`), shown as the strip `id`: the page reads its
    /// colours as it reads a strip's on a pin.
    pub fn with_led_chip<T: chips::led::LedArray + Send + 'static>(self, id: &'static str, chip: &Shared<T>) -> Self {
        let c: Shared<dyn chips::led::LedArray + Send> = chip.clone();
        self.with_led_chip_shared(id, c)
    }
    /// `with_led_chip` for a chip held as a trait object.
    pub fn with_led_chip_shared(mut self, id: &'static str, chip: Shared<dyn chips::led::LedArray + Send>) -> Self {
        let leds = chip.lock().unwrap().colors().len();
        self.strips.push(StripPort { id, pin: NO_PIN, strip: Strip::new(leds) });
        self.led_chips.push((self.strips.len() - 1, chip));
        self
    }
    /// Copy the colours of chip-driven LED strings into their strips.
    fn follow_led_chips(&mut self) {
        for (i, chip) in &self.led_chips {
            let colors = chip.lock().unwrap().colors();
            let strip = &mut self.strips[*i].strip;
            if strip.leds != colors { strip.leds = colors; strip.updates += 1; strip.frames += 1; self.state_version += 1; }
        }
    }
    /// A resistor on the board that pulls `pin` up (`high`) or down: its level while nothing
    /// drives it, whatever pull the pad has.
    pub fn with_pull(mut self, pin: u8, high: bool) -> Self { self.pulls.push((pin, high)); self }
    /// A wire between SoC pins: they have one level, whichever drives it.
    pub fn with_wire(mut self, pins: &[u8]) -> Self { self.wires.push(pins.iter().fold(0, |m, p| m | 1 << p)); self }
    /// A rotary encoder `id` (a key of kind `encoder` in the look) on pins `clk` and `dt`.
    pub fn with_encoder(mut self, id: &'static str, clk: u8, dt: u8) -> Self {
        self.encoders.push(EncoderPort { id, clk, dt, levels: (true, true), pending: Default::default(), next_ns: 0 }); self
    }
    /// Turn encoder `id` by `steps` detents, clockwise when positive: its transitions are played
    /// as time passes.
    pub fn turn_encoder(&mut self, id: &str, steps: i64) -> bool {
        let now = self.ns(self.cycle);
        let Some(e) = self.encoders.iter_mut().find(|e| e.id.eq_ignore_ascii_case(id)) else { return false };
        if e.pending.is_empty() { e.next_ns = now.max(e.next_ns); }
        for _ in 0..steps.unsigned_abs().min(1000) {
            let (a, b) = (e.clk, e.dt);
            let cycle = if steps > 0 { [(a, false), (b, false), (a, true), (b, true)] } else { [(b, false), (a, false), (b, true), (a, true)] };
            e.pending.extend(cycle);
        }
        true
    }
    /// Play the encoders' transitions that are due by `now`.
    fn advance_encoders(&mut self, now: u64) {
        let mut edges = Vec::new();
        for e in &mut self.encoders {
            while e.next_ns <= now {
                let Some((pin, level)) = e.pending.pop_front() else { break };
                if pin == e.clk { e.levels.0 = level } else { e.levels.1 = level }
                edges.push((pin, level));
                e.next_ns += ENCODER_PHASE_NS;
            }
        }
        for (pin, level) in edges { self.contact(pin, !level); }
    }
    /// The level the board gives a pin the SoC does not drive: what a part drives, else the pull on
    /// the board; `None` when it floats.
    pub fn level_of(&self, pin: u8) -> Option<bool> {
        let (up, down) = self.board_pulls();
        self.input_levels().iter().rev().find(|l| l.0 == pin).map(|l| l.1).or(if up >> pin & 1 != 0 { Some(true) } else { (down >> pin & 1 != 0).then_some(false) })
    }
    pub fn with_speaker(mut self, pin: u8) -> Self { self.speaker_pin = Some(pin); self }
    /// A part on a UART: it hears the SoC's TX pin `soc_tx` and drives its RX pin `soc_rx`
    /// (`Wiring::uart_power` supplies it). `--debug modem` makes it say what it does.
    pub fn with_uart<T: chips::radio::UartPart + 'static>(self, soc_tx: u8, soc_rx: u8, part: &Shared<T>) -> Self {
        let p: Shared<dyn chips::radio::UartPart> = part.clone();
        self.with_uart_shared(soc_tx, soc_rx, p, std::any::type_name::<T>())
    }
    /// `with_uart` for a part held as a trait object, with its model's type name.
    pub fn with_uart_shared(mut self, soc_tx: u8, soc_rx: u8, part: Shared<dyn chips::radio::UartPart>, type_name: &'static str) -> Self {
        part.lock().unwrap().set_debug(esp_soc::DebugFlags::from_env().has("modem"));
        self.uarts.push(UartLink { soc_tx, soc_rx, part: part.clone(), lines: Vec::new(), sent: 0, heard: 0 });
        self.typed(&part, type_name)
    }
    /// A part on the SoC's USB pins in place of a connector for a computer (a cellular dongle),
    /// which the SoC's USB controller in host mode drives; supplied while the board is.
    /// `--debug modem` makes it say what it does.
    pub fn with_usb<T: chips::radio::UsbPart + 'static>(self, part: &Shared<T>) -> Self {
        let p: Shared<dyn chips::radio::UsbPart> = part.clone();
        self.with_usb_shared(p, std::any::type_name::<T>())
    }
    /// `with_usb` for a part held as a trait object, with its model's type name.
    pub fn with_usb_shared(mut self, part: Shared<dyn chips::radio::UsbPart>, type_name: &'static str) -> Self {
        part.lock().unwrap().set_debug(esp_soc::DebugFlags::from_env().has("modem"));
        self.usb = Some(part.clone());
        self.typed(&part, type_name)
    }
    /// A control line of the part added last with `with_uart`, on SoC pin `pin`: one the part
    /// drives (an input of the SoC) or one the SoC drives, by the part's name for it.
    pub fn with_uart_line(mut self, pin: u8, name: &'static str, part_drives: bool) -> Self {
        self.uarts.last_mut().expect("with_uart_line: no UART part yet").lines.push((pin, name, part_drives));
        self
    }
    /// What the UART parts' output lines did, onto their pins.
    fn follow_uart_lines(&mut self, now_us: u64) {
        let mut edges = Vec::new();
        for u in &self.uarts {
            if !u.lines.iter().any(|l| l.2) { continue; }
            for (name, level, at) in u.part.lock().unwrap().lines_out(now_us) {
                if let Some(&(pin, _, _)) = u.lines.iter().find(|l| l.2 && l.1 == name) {
                    edges.push(BoardEdge { cycle: self.cycle_at_ns(at * 1000), pin, level });
                }
            }
        }
        self.edges.extend(edges);
    }
    /// A part that drives I2S data input `pin` of the SoC from what it hears (`Rails::audio_in_power` supplies it).
    pub fn with_audio_in<T: AudioIn + 'static>(self, pin: u8, chip: &Shared<T>) -> Self { let c: Shared<dyn AudioIn> = chip.clone(); self.with_audio_in_shared(pin, c, std::any::type_name::<T>()) }
    /// `with_audio_in` for a part held as a trait object, with its model's type name.
    pub fn with_audio_in_shared(mut self, pin: u8, chip: Shared<dyn AudioIn>, type_name: &'static str) -> Self { self.audio_in.push(AudioPort { pin, chip: chip.clone(), frames: 0, peak: 0, clock: Default::default() }); self.typed(&chip, type_name) }
    /// A part that plays what the SoC sends on I2S data output `pin` (`Rails::audio_out_power` supplies it).
    pub fn with_audio_out<T: AudioOut + 'static>(self, pin: u8, chip: &Shared<T>) -> Self { let c: Shared<dyn AudioOut> = chip.clone(); self.with_audio_out_shared(pin, c, std::any::type_name::<T>()) }
    /// `with_audio_out` for a part held as a trait object, with its model's type name.
    pub fn with_audio_out_shared(mut self, pin: u8, chip: Shared<dyn AudioOut>, type_name: &'static str) -> Self { self.audio_out.push(AudioPort { pin, chip: chip.clone(), frames: 0, peak: 0, clock: Default::default() }); self.typed(&chip, type_name) }
    /// An audio chip's capture side on I2S data input `pin`: the page's microphone reaches its
    /// inputs and what its registers make of it reaches the SoC (`chips::audio::ChipIn`).
    pub fn with_audio_chip_in<T: chips::audio::AudioChip + Send + 'static>(self, pin: u8, chip: &Shared<T>) -> Self {
        self.with_audio_in(pin, &shared(chips::audio::ChipIn::new(chip.clone()))).chip_side(chip, true, pin)
    }
    /// An audio chip's playback side on I2S data output `pin` (`chips::audio::ChipOut`).
    pub fn with_audio_chip_out<T: chips::audio::AudioChip + Send + 'static>(self, pin: u8, chip: &Shared<T>) -> Self {
        self.with_audio_out(pin, &shared(chips::audio::ChipOut::new(chip.clone()))).chip_side(chip, false, pin)
    }
    /// An audio chip's playback side on I2S data output `pin` followed by a part on its analog
    /// output (a codec and its speaker amplifier). The wiring drives the amplifier's enable
    /// through the part; `Rails::audio_out_power` supplies the chip.
    pub fn with_audio_chip_out_then<T: chips::audio::AudioChip + Send + 'static, A: chips::audio::AudioChip + Send + 'static>(self, pin: u8, chip: &Shared<T>, amp: &Shared<A>) -> Self {
        self.with_audio_out(pin, &shared(chips::audio::ChipOut::new(chip.clone()).then(amp.clone()))).chip_side(chip, false, pin)
    }
    /// A chip on both an input and an output line hears its own playback through its internal
    /// loopback (the ES8311's DAC into its ADC data, register 0x44).
    fn chip_side<T: ?Sized>(self, chip: &Shared<T>, capture: bool, pin: u8) -> Self {
        let at = std::sync::Arc::as_ptr(chip) as *const () as usize;
        self.chip_side_at(at, capture, pin)
    }
    /// `chip_side` by the address of the chip's handle.
    pub(crate) fn chip_side_at(mut self, at: usize, capture: bool, pin: u8) -> Self {
        if let Some(&(_, _, other)) = self.chip_sides.iter().find(|c| c.0 == at && c.1 != capture) {
            let (i, o) = if capture { (pin, other) } else { (other, pin) };
            self.add_reference(i, o);
        }
        self.chip_sides.push((at, capture, pin));
        self
    }
    fn add_reference(&mut self, in_pin: u8, out_pin: u8) {
        if !self.references.iter().any(|r| r.0 == in_pin && r.1 == out_pin) { self.references.push((in_pin, out_pin, Default::default())); }
    }
    /// The board wires analog `inputs` of the part on I2S data input `in_pin` (bit n = its input
    /// n + 1: `chips::audio::es7210::MIC3`, or 1 left and 2 right of a stereo codec) to the
    /// output of the codec on I2S data output `out_pin` (an echo reference). They hear what that
    /// codec drives, frame for frame, before any amplifier after it: its first output, through
    /// `resistors` (`chips::audio::Line`: ohms in series, ohms across the input). Add the parts on
    /// both lines first.
    pub fn with_audio_reference(mut self, in_pin: u8, out_pin: u8, inputs: u8, (series, shunt): (f32, f32)) -> Self {
        let dbv = self.audio_out.iter().find(|p| p.pin == out_pin).expect("with_audio_reference: no part on that output yet").chip.lock().unwrap().line_out_dbv();
        let port = self.audio_in.iter().find(|p| p.pin == in_pin).expect("with_audio_reference: no part on that input yet");
        port.chip.lock().unwrap().set_reference_inputs(inputs, chips::audio::Line { dbv, series, shunt });
        self.add_reference(in_pin, out_pin);
        self
    }
    /// The echo references: (data input, data output, the inputs wired to it) for each wired
    /// reference and each chip's internal loopback (inputs 0).
    pub fn audio_references(&self) -> Vec<(u8, u8, u8)> {
        self.references.iter().map(|r| (r.0, r.1, self.audio_in.iter().find(|p| p.pin == r.0).map_or(0, |p| p.chip.lock().unwrap().reference_inputs()))).collect()
    }
    /// The clock pins of the part last put on I2S data input (`input`) or output `pin`: it hears
    /// only what the clocks on them let it (`audio_clock`).
    pub fn with_audio_clock(mut self, pin: u8, input: bool, clock: audio_clock::PortClock) -> Self {
        let port = if input { self.audio_in.iter_mut().rev().find(|p| p.pin == pin).map(|p| &mut p.clock) } else { self.audio_out.iter_mut().rev().find(|p| p.pin == pin).map(|p| &mut p.clock) };
        *port.expect("with_audio_clock: no part on that line yet") = clock;
        self
    }
    /// A microphone without a control interface on I2S data input `pin`.
    pub fn with_microphone(self, pin: u8) -> Self { self.with_audio_in(pin, &shared(Microphone)) }
    /// A camera sensor on the DVP port (put it on an I2C bus as well, for its SCCB side), with
    /// the SoC pins its PWDN (active high) and RESETB (active low) hang on, where they do.
    pub fn with_camera<T: CameraSensor + 'static>(self, chip: &Shared<T>, pwdn_pin: Option<u8>, reset_pin: Option<u8>) -> Self {
        let c: Shared<dyn CameraSensor> = chip.clone();
        self.with_camera_shared(c, std::any::type_name::<T>(), pwdn_pin, reset_pin)
    }
    /// The SoC pins the camera last put on drives its DVP port on: the SoC's camera interface
    /// sees its frames only through the pins its GPIO matrix routes from them.
    pub fn camera_on_dvp(mut self, pins: esp_soc::board::DvpPins) -> Self {
        self.camera.as_mut().expect("camera_on_dvp: no camera yet").dvp = Some(pins);
        self
    }
    /// `with_camera` for a sensor held as a trait object, with its model's type name.
    pub fn with_camera_shared(mut self, chip: Shared<dyn CameraSensor>, type_name: &'static str, pwdn_pin: Option<u8>, reset_pin: Option<u8>) -> Self {
        self.camera = Some(CameraPort::new(chip.clone(), pwdn_pin, reset_pin));
        self.typed(&chip, type_name)
    }
    /// Bus lines driven by an IO expander's outputs (a panel's 3-wire SPI bit-banged through
    /// it): `lines` pairs the expander's pins with the numbers the lines have on the board's
    /// buses, numbers no SoC pin uses (64 and up). A pin that is an input reads high (pulled up).
    /// When firmware changes several at once, they move in the order given here: list the
    /// select first and the clock last.
    pub fn with_expander_lines<T: chips::io_expander::IoExpander + Send + 'static>(self, chip: &Shared<T>, lines: &[(u8, u8)]) -> Self {
        let c: Shared<dyn chips::io_expander::IoExpander + Send> = chip.clone();
        self.with_expander_lines_shared(c, lines)
    }
    /// `with_expander_lines` for an expander held as a trait object.
    pub fn with_expander_lines_shared(mut self, chip: Shared<dyn chips::io_expander::IoExpander + Send>, lines: &[(u8, u8)]) -> Self {
        self.expander_lines.push((chip, lines.iter().map(|&(pin, line)| (pin, line, true)).collect()));
        self
    }
    /// A part that comes back in its power-on state when its supply goes and returns, the board's or
    /// the one `gate` says it has: `state` as it is now is what it comes back in.
    pub fn with_cold_start(mut self, state: ChipState, gate: Option<PowerGate>) -> Self {
        let mut s = emu_snap::Snapper::saver();
        state(&mut s);
        let made = s.finish().expect("a chip's state saves");
        self.cold.push(ColdPart { state, made, gate, supplied: false });
        self
    }
    /// The supply of the parts `lost` names went away: they forget what firmware told them. What the
    /// world does to them (how the board is held, the light on it) stays.
    fn lose_registers(&mut self, lost: impl Fn(&ColdPart) -> bool) {
        let motion = self.imu.as_ref().map(|c| c.lock().unwrap().motion());
        let environment = self.env.as_ref().map(|c| c.lock().unwrap().environment());
        let light = self.light.as_ref().map(|c| c.lock().unwrap().light());
        let field = self.mag.as_ref().map(|c| c.lock().unwrap().field());
        for c in &self.cold { if lost(c) { c.lose(); } }
        if let (Some(c), Some(m)) = (&self.imu, motion) { c.lock().unwrap().set_motion(m); }
        if let (Some(c), Some(e)) = (&self.env, environment) { c.lock().unwrap().set_environment(e); }
        if let (Some(c), Some(l)) = (&self.light, light) { c.lock().unwrap().set_light(l); }
        if let (Some(c), Some(f)) = (&self.mag, field) { c.lock().unwrap().set_field(f); }
        self.advance_slow_parts();
    }
    /// Assembled: bring the parts in line with the wiring's power-on state.
    pub fn ready(mut self) -> Self { self.next_step = self.cycle_at_ns(self.advanced_ns + SLOW_PARTS_STEP_NS); self.watched = self.wiring.watched_pins() | self.camera.as_ref().map_or(0, CameraPort::pin_mask); self.refresh(); self }

    /// For tests: hold a line of the wiring (`Wiring::force_line`) and apply what follows.
    pub fn force_line(&mut self, name: &str, asserted: Option<bool>) -> bool {
        let known = self.wiring.force_line(name, asserted);
        self.refresh();
        known
    }

    // ---------------------------------------------------------------- parts
    /// The display on an SPI bus, if there is one.
    pub fn panel(&self) -> Option<&dyn Display> { self.spi.iter().find_map(|b| b.panel_ref()) }
    pub fn panel_mut(&mut self) -> Option<&mut Box<dyn Display>> { self.spi.iter_mut().find_map(|b| b.panel_mut()) }
    /// `f` applied to the display the board shows: one set with `with_display`, else the SPI one.
    pub fn with_shown<R>(&self, f: impl FnOnce(&dyn Display) -> R) -> Option<R> {
        match &self.display_chip { Some(d) => Some(f(&*d.lock().unwrap())), None => self.panel().map(f) }
    }
    fn reset_displays(&mut self) {
        if let Some(p) = self.panel_mut() { p.reset(); }
        if let Some(d) = &self.display_chip { d.lock().unwrap().reset(); }
    }
    /// The board's card socket: the one the SD host reaches, else one on an SPI bus.
    fn card_slot(&self) -> Option<CardSlot> { self.sd_host.first().map(|(_, s)| s.clone()).or_else(|| self.spi.iter().find_map(|b| b.card_slot().cloned())) }
    fn alive(&self) -> Alive {
        Alive { panel: self.rails.powered && self.rails.panel_power && !self.rails.panel_reset, card: self.rails.powered && self.rails.card_power }
    }
    /// A level a part puts on a SoC pin. Lines from `EXT_PIN` up do not reach the SoC (an
    /// expander's pin a part answers on is read through the expander, not modelled).
    fn edge(&mut self, pin: u8, level: bool) {
        if pin >= EXT_PIN { return; }
        // edges are delivered before what is let go: a pin driven again is not let go any more
        self.released.retain(|&p| p != pin);
        self.edges.push(BoardEdge { cycle: self.cycle, pin, level });
    }
    /// A contact on `pin` closes to ground, or opens and drives nothing: the pin's pull-up, or
    /// what the SoC puts out, then makes its level.
    fn contact(&mut self, pin: u8, closed: bool) {
        let closed = closed || self.boot_low == Some(pin) || self.keys.iter().any(|k| k.expander.is_none() && k.down && k.pin == pin);
        if closed { self.edge(pin, false); } else if pin < EXT_PIN && !self.released.contains(&pin) { self.released.push(pin); }
    }

    /// The USB connectors that are serial ports to a computer.
    fn serial_connectors(&self) -> impl Iterator<Item = UsbPort> { self.info.usb_ports().into_iter().filter(|p| p.kind != UsbKind::Otg) }
    /// Ask the wiring what the parts get now and apply what changed.
    fn refresh(&mut self) {
        let mut rails = self.wiring.rails(&self.lines);
        if let Some(p) = &self.pmic { rails.powered &= p.lock().unwrap().powered(); }
        if self.rails.powered && !rails.powered {
            // an expander's outputs float again: the lines are not what they were
            self.lose_registers(|_| true);
            rails = Rails { powered: false, ..self.wiring.rails(&self.lines) };
        }
        let on = |c: &ColdPart| c.gate.as_ref().is_none_or(|g| g.load(std::sync::atomic::Ordering::Relaxed));
        if self.cold.iter().any(|c| on(c) != c.supplied) {
            self.lose_registers(|c| c.supplied && !on(c));
            for c in &mut self.cold { c.supplied = on(c); }
        }
        if rails != self.rails {
            let old = std::mem::replace(&mut self.rails, rails.clone());
            self.state_version += 1;
            let panel_lost = (old.powered && !rails.powered) || (old.panel_power && !rails.panel_power) || (!old.panel_reset && rails.panel_reset);
            let card_lost = (old.powered && !rails.powered) || (old.card_power && !rails.card_power);
            if panel_lost { self.reset_displays(); }
            let alive = |r: &Rails| r.powered && r.panel_power && !r.panel_reset;
            if alive(&old) != alive(&rails) {
                let now = alive(&rails);
                if let Some(p) = self.panel_mut() { p.set_alive(now); }
                if let Some(d) = &self.display_chip { d.lock().unwrap().set_alive(now); }
                let mut edges = Vec::new();
                for bus in &mut self.spi { bus.update_busy(&mut edges); }
                for (pin, level) in edges { self.edge(pin, level); }
            }
            self.card_power.store(rails.powered && rails.card_power, std::sync::atomic::Ordering::Relaxed);
            if card_lost { if let Some(slot) = self.card_slot() { if let Some(c) = slot.lock().unwrap().as_mut() { c.power_cycle(); } } }
            if old.touch_reset != rails.touch_reset {
                if let Some(t) = &self.touch {
                    let mut chip = t.chip.lock().unwrap();
                    // a strap the chip latches from its interrupt line when reset ends (Goodix address)
                    // (an interrupt line that does not reach a SoC pin is the wiring's to tell)
                    // undriven, the line sits where the board's resistor pulls it
                    if let Some(pin) = t.int_pin {
                        let pulled = self.pulls.iter().find(|&&(p, _)| p == pin).map(|&(_, high)| high);
                        chip.int_driven(self.lines.driven(pin).or(pulled));
                    }
                    chip.set_reset(rails.touch_reset);
                }
            }
            let (audio_in, audio_out) = (rails.powered && rails.audio_in_power, rails.powered && rails.audio_out_power);
            if (old.powered && old.audio_in_power) != audio_in { for p in &self.audio_in { p.chip.lock().unwrap().set_powered(audio_in); } }
            if (old.powered && old.audio_out_power) != audio_out { for p in &self.audio_out { p.chip.lock().unwrap().set_powered(audio_out); } }
            if old.powered != rails.powered { if let Some(u) = &self.usb { u.lock().unwrap().set_powered(rails.powered); } }
        }
        let uart = self.rails.powered && self.wiring.uart_power(&self.rails);
        if uart != self.uart_powered {
            self.uart_powered = uart;
            let now = self.ns(self.cycle) / 1000;
            for u in &self.uarts { u.part.lock().unwrap().set_powered(uart, now); }
        }
        self.follow_expander_lines();
        self.follow_led_chips();
        if let Some(c) = &mut self.camera { c.follow(&self.lines, self.rails.powered, self.wiring.camera_lines(&self.rails)); }
        let spec = self.with_shown(|p| *p.spec());
        let inputs = self.wiring.inputs(&self.rails, spec.as_ref());
        if inputs != self.extra_inputs {
            for &(pin, level) in &inputs { if !self.extra_inputs.contains(&(pin, level)) { self.edge(pin, level); } }
            // a pin the wiring no longer drives is left to its pulls
            for (pin, _) in std::mem::take(&mut self.extra_inputs) { if !inputs.iter().any(|&(p, _)| p == pin) { self.contact(pin, false); } }
            self.extra_inputs = inputs;
        }
        let ext = self.wiring.ext_lines();
        if ext != self.ext_levels {
            for &(pin, level) in &ext { if !self.ext_levels.contains(&(pin, level)) { self.pin_change(pin, level); } }
            self.ext_levels = ext;
        }
        self.update_touch_int();
    }
    /// The next step of the parts that keep time, and what they drive after it.
    fn step_slow_parts(&mut self) {
        self.cycle = self.cycle.max(self.next_step);
        self.advanced_ns += SLOW_PARTS_STEP_NS;
        self.next_step = self.cycle_at_ns(self.advanced_ns + SLOW_PARTS_STEP_NS);
        if let Some(p) = &self.pmic { let load = self.wiring.load_ma(&self.rails); p.lock().unwrap().advance(self.advanced_ns, load); }
        if let Some(c) = &self.rtc { c.lock().unwrap().advance(self.advanced_ns); }
        self.advance_slow_parts();
        self.wiring.advance(self.advanced_ns, &self.rails);
        self.refresh();
    }
    /// The parts the board supplies, at the last step.
    fn advance_slow_parts(&self) {
        let now = self.advanced_ns;
        if let Some(t) = &self.touch { t.chip.lock().unwrap().advance(now); }
        if let Some(c) = &self.imu { c.lock().unwrap().advance(now); }
        if let Some(c) = &self.env { c.lock().unwrap().advance(now); }
        if let Some(c) = &self.light { c.lock().unwrap().advance(now); }
        if let Some(c) = &self.mag { c.lock().unwrap().advance(now); }
    }
    /// What the expanders' outputs drive onto bus lines reaches the buses as pin changes.
    fn follow_expander_lines(&mut self) {
        let mut changes = Vec::new();
        for (chip, lines) in &mut self.expander_lines {
            let chip = chip.lock().unwrap();
            for (pin, line, last) in lines.iter_mut() {
                let level = chip.output(*pin).unwrap_or(true);
                if level != *last { *last = level; changes.push((*line, level)); }
            }
        }
        for (line, level) in changes { self.pin_change(line, level); }
    }
    fn update_touch_int(&mut self) {
        let Some(t) = &mut self.touch else { return };
        let level = !(self.rails.powered && t.chip.lock().unwrap().int_low());
        if level != t.int_level {
            t.int_level = level;
            if let Some(pin) = t.int_pin { self.edge(pin, level); }
        }
    }
    fn set_key(&mut self, id: &str, down: bool) -> bool {
        let Some(k) = self.keys.iter_mut().find(|k| k.id.eq_ignore_ascii_case(id)) else {
            if let Some(k) = self.ladder_keys.iter_mut().find(|k| k.0.eq_ignore_ascii_case(id)) {
                if k.3 != down { k.3 = down; self.state_version += 1; }
                return true;
            }
            if let (Some(&(_, n)), Some(t)) = (self.touch_keys.iter().find(|(k, _)| k.eq_ignore_ascii_case(id)), &self.touch) {
                if !t.chip.lock().unwrap().key(n, down) { return false; }
                self.state_version += 1;
                self.refresh();
                return true;
            }
            if !self.wiring.key(id, down) { return false; }
            self.state_version += 1;
            self.refresh();
            return true;
        };
        if k.down == down { return true; }
        k.down = down;
        self.state_version += 1;
        match &k.expander {
            Some((e, n)) => { e.lock().unwrap().set_input(*n, !down); self.refresh(); }
            None => { let pin = k.pin; self.contact(pin, down); }
        }
        true
    }
    fn pin_change(&mut self, pin: u8, level: bool) {
        let alive = self.alive();
        let mut edges = Vec::new();
        for bus in &mut self.spi { bus.pin_change(pin, level, alive, &mut edges); }
        for (pin, level) in edges { self.edge(pin, level); }
    }
}


/// The kinds (`t`) of board command a board takes (`{"t":"board","cmd":{...}}`), each described
/// in `api/openapi.yaml` (`BoardCommand`); a test holds the two together.
pub const BOARD_COMMANDS: &[&str] = &["power", "battery", "key", "encoder", "imu", "touch", "env", "light", "mag", "rtc", "sd", "lcd", "camera"];

/// What a member of a board command holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Member { Flag, Number, Text, Vector }
/// The members a kind of board command takes besides `t`.
pub fn board_command_members(kind: &str) -> &'static [(&'static str, Member)] {
    use Member::*;
    match kind {
        "power" => &[("usb", Flag), ("bus5v", Flag)],
        "battery" => &[("present", Flag), ("level", Number), ("temperature", Number)],
        "key" => &[("name", Text), ("down", Flag)],
        "encoder" => &[("name", Text), ("steps", Number)],
        "imu" => &[("accel", Vector), ("gyro", Vector), ("temperature", Number)],
        "touch" => &[("id", Number), ("x", Number), ("y", Number), ("down", Flag)],
        "env" => &[("temperature", Number), ("humidity", Number), ("pressure", Number), ("gas", Number)],
        "light" => &[("lux", Number), ("infrared", Number), ("proximity", Number)],
        "mag" => &[("field", Vector)],
        "rtc" => &[("unix", Number)],
        "sd" => &[("action", Text), ("megabytes", Number), ("path", Text), ("read_only", Flag)],
        "lcd" => &[("variant", Text)],
        "camera" => &[("source", Text), ("path", Text)],
        _ => &[],
    }
}
/// The largest number a board command may hold: seconds to the year 9999 for a clock, a million
/// of any physical quantity's unit.
fn largest(member: &str) -> f64 { if member == "unix" { 253_402_300_799.0 } else { 1e6 } }

/// Whether `cmd` holds only members its `kind` takes, each of its type and in reach: a misspelt
/// one would otherwise do nothing and be answered as done.
fn check_command(kind: &str, cmd: &Json) -> Result<(), String> {
    let Json::Obj(given) = cmd else { return Err("a board command is an object".into()) };
    let takes = board_command_members(kind);
    for (name, v) in given.iter().filter(|m| m.0 != "t") {
        let Some((_, member)) = takes.iter().find(|m| m.0 == name) else {
            return Err(format!("{kind}: no member {name:?} (it takes {})", takes.iter().map(|m| m.0).collect::<Vec<_>>().join(", ")));
        };
        let number = |v: &Json| v.as_f64().is_some_and(|x| x.abs() <= largest(name));
        let (ok, what) = match member {
            Member::Flag => (matches!(v, Json::Bool(_) | Json::Int(0 | 1)) || matches!(v, Json::Str(s) if ["0", "1", "true", "false"].contains(&s.as_str())), "true or false"),
            Member::Number => (number(v), "a number in its range"),
            Member::Text => (matches!(v, Json::Str(_)), "a string"),
            Member::Vector => (v.as_arr().is_some_and(|a| a.len() == 3 && a.iter().all(number)), "three numbers in their range"),
        };
        if !ok { return Err(format!("{kind}: {name} must be {what}")); }
    }
    Ok(())
}

impl BoardModel for Board {
    fn name(&self) -> &'static str { &self.info.id }
    fn set_time_base(&mut self, cycles_per_second: u64) { if cycles_per_second != 0 { self.cycles_per_second = cycles_per_second; self.next_step = self.cycle_at_ns(self.advanced_ns + SLOW_PARTS_STEP_NS); } }

    fn gpio_changes(&mut self, changes: &[(u8, bool)]) {
        self.gpio_events += changes.len() as u64;
        for &(pin, level) in changes { self.pin_change(pin, level); }
        if let Some(port) = &mut self.hub75 {
            for &(pin, level) in changes {
                let Some(j) = port.pins.iter().position(|&p| p == pin) else { continue };
                port.levels = if level { port.levels | 1 << j } else { port.levels & !(1 << j) };
                port.panel.lock().unwrap().lines(port.levels);
            }
        }
        if self.uarts.iter().any(|u| !u.lines.is_empty()) {
            let now = self.ns(self.cycle) / 1000;
            for &(pin, level) in changes {
                for u in &self.uarts {
                    for &(p, name, part_drives) in &u.lines { if p == pin && !part_drives { u.part.lock().unwrap().line_in(name, level, now); } }
                }
            }
            self.follow_uart_lines(now);
        }
    }
    /// Output changes with the drive masks: where a master toggling an I2C bus's pins itself is
    /// followed (a line is low only while a pin drives it low), and where pins that switch a
    /// part — a reset line, a backlight enable — are seen.
    fn gpio_output_at(&mut self, cycle: u64, changes: &[(u8, bool)], enabled: u64, output: u64) {
        self.cycle = self.cycle.max(cycle);
        let lines_changed = ((enabled ^ self.lines.out_enable) | (output ^ self.lines.out_level)) & self.watched != 0;
        let newly_driven = enabled & !self.lines.out_enable;
        self.lines.out_enable = enabled; self.lines.out_level = output;
        if newly_driven != 0 {
            for pin in (0..64u8).filter(|p| newly_driven & (1u64 << p) != 0) {
                for bus in &mut self.spi { bus.pin_driven(pin, output & (1u64 << pin) != 0); }
            }
        }
        if self.rails.powered {
            let released = |pin: u8| !(enabled & (1u64 << pin) != 0 && output & (1u64 << pin) == 0);
            let mut holds = Vec::new();
            for bus in &mut self.i2c { if let Some(low) = bus.lines(released(bus.scl), released(bus.sda)) { holds.push((bus.sda, low)); } }
            for (sda, low) in holds { if low { self.edge(sda, false); } else { self.released.push(sda); } }
        }
        if !changes.is_empty() { self.gpio_changes(changes); }
        if lines_changed { self.refresh(); }
    }
    fn gpio_events(&self) -> u64 { self.gpio_events }
    fn released_inputs(&mut self) -> Vec<u8> { std::mem::take(&mut self.released) }
    fn pwm_changed(&mut self, pin: u8, signal: Option<(f64, f64)>) {
        if let Some(slot) = self.lines.pwm.get_mut(pin as usize) { *slot = signal; }
        self.refresh();
    }
    fn rmt_frame(&mut self, pin: u8, bits: &[bool]) {
        for s in &mut self.strips { if s.pin == pin { let before = s.strip.updates; s.strip.frame(bits); if s.strip.updates != before { self.state_version += 1; } } }
    }
    fn speaker_pin(&self) -> Option<u8> { self.speaker_pin }
    fn mic_input(&mut self, rate: u32, samples: &[i16]) { self.air.feed(rate, samples); }
    fn set_world(&mut self, clock: &world::Clock) { self.air.seed(clock.stream(0, "microphone-noise")); }
    fn i2s_pins(&mut self, pins: &esp_soc::board::I2sPins) { self.i2s_pins = Some(pins.clone()); }
    fn i2s_input(&mut self, pin: u8, rate: u32, slots: u8, frames: usize) -> Option<Vec<i16>> {
        use audio_clock::Heard;
        let port = self.audio_in.iter_mut().find(|p| p.pin == pin)?;
        let heard = self.i2s_pins.as_ref().map_or(Heard::Clocked, |pins| port.clock.input(pins));
        if heard == Heard::Silent { return None; }
        // words the PDM filter reads: four a sample, taken from the part at four times the rate
        let (rate, frames) = if heard == Heard::Garbled && !port.clock.pdm { (rate * 4, frames * 4) } else { (rate, frames) };
        let out = match self.references.iter_mut().find(|r| r.0 == pin) {
            Some((_, _, played)) => {
                let reference: Vec<i16> = (0..frames).map(|_| played.pop_front().unwrap_or(0)).collect();
                port.chip.lock().unwrap().capture_with_reference(&mut self.air, rate, slots, frames, &reference)
            }
            None => port.chip.lock().unwrap().capture(&mut self.air, rate, slots, frames),
        };
        let out = if self.rails.audio_in_analog { out } else { out.map(|s| vec![0; s.len()]) };
        let out = match heard {
            Heard::Garbled if port.clock.pdm => out.map(|s| audio_clock::pdm_as_words(&s)),
            Heard::Garbled => out.map(|s| audio_clock::words_as_pdm(&s)),
            _ => out,
        };
        if let Some(samples) = &out { port.frames += samples.len() as u64 / slots.max(1) as u64; port.peak = port.peak.max(peak(samples)); }
        out
    }
    fn i2s_output(&mut self, pin: u8, rate: u32, channels: u8, samples: &mut [i16]) {
        let referenced = self.references.iter().any(|r| r.1 == pin);
        let mut tap = Vec::new();
        let pins = self.i2s_pins.as_ref();
        for (n, p) in self.audio_out.iter_mut().filter(|p| p.pin == pin).enumerate() {
            // a part without a clock it can play on plays nothing
            if pins.is_some_and(|pins| p.clock.output(pins) != audio_clock::Heard::Clocked) {
                samples.fill(0);
                if referenced && n == 0 { tap.extend(std::iter::repeat_n(0, samples.len() / channels.max(1) as usize)); }
                continue;
            }
            let mut chip = p.chip.lock().unwrap();
            if referenced && n == 0 { chip.play_tapped(rate, channels, samples, &mut tap); } else { chip.play(rate, channels, samples); }
            drop(chip);
            if !self.rails.audio_out_analog { samples.fill(0); tap.fill(0); }
            p.frames += samples.len() as u64; p.peak = p.peak.max(peak(samples));
        }
        for (_, _, played) in self.references.iter_mut().filter(|r| r.1 == pin) {
            played.extend(tap.iter().copied());
            // a quarter of a second at most: an input that is not running does not take it
            let cap = (rate / 4).max(1024) as usize;
            while played.len() > cap { played.pop_front(); }
        }
    }
    fn i2s_input_tdm_bits(&self, pin: u8) -> Option<u8> { self.audio_in.iter().find(|p| p.pin == pin)?.chip.lock().unwrap().tdm_slot_bits() }
    fn camera_frame(&mut self) -> Option<(u32, u32, std::sync::Arc<Vec<u8>>)> {
        if !self.rails.powered { return None; }
        self.camera.as_mut()?.frame()
    }
    fn set_camera_picture(&mut self, p: esp_soc::picture::Picture) -> Result<(), &'static str> {
        let image = chips::camera::Image::new(p.w, p.h, p.rgb).ok_or("bad camera picture")?;
        self.camera.as_mut().ok_or("no camera on this board")?.show(image, false);
        self.state_version += 1;
        Ok(())
    }
    fn camera_preview(&self, w: u32, h: u32) -> Option<Vec<u8>> { self.camera.as_ref().map(|c| c.preview(w, h)) }
    fn camera_dvp(&self) -> Option<esp_soc::board::DvpPins> { self.camera.as_ref()?.dvp }
    fn encoder(&self) -> Option<(u8, u8)> { self.encoders.first().map(|e| (e.clk, e.dt)) }
    fn board_wires(&self) -> Vec<u64> { self.wires.clone() }
    /// An I2C bus's lines have their pull-up resistors on the board, and so have the contacts to
    /// ground (keys, encoders: a guess where no schematic says, as firmware that sets no pull of
    /// its own needs one); `with_pull` adds others, and says what a pin has where it differs.
    fn board_pulls(&self) -> (u64, u64) {
        let contacts = self.keys.iter().filter(|k| k.expander.is_none()).map(|k| k.pin).chain(self.encoders.iter().flat_map(|e| [e.clk, e.dt]));
        let up = self.i2c.iter().flat_map(|b| [b.sda, b.scl]).chain(contacts).filter(|&p| p < EXT_PIN).fold(0, |m, p| m | 1u64 << p);
        self.pulls.iter().fold((up, 0), |(u, d), &(pin, high)| if high { (u | 1 << pin, d & !(1 << pin)) } else { (u & !(1 << pin), d | 1 << pin) })
    }
    fn named_pin(&self, name: &str) -> Option<u8> { self.keys.iter().find(|k| k.id.eq_ignore_ascii_case(name) && k.expander.is_none()).map(|k| k.pin) }

    /// Every chip answers whichever controller the firmware routes to its pins.
    fn i2c_devices(&mut self) -> Vec<(u8, u8, Box<dyn I2cDevice>)> {
        let mut v = Vec::new();
        for bus in &self.i2c { for controller in 0..self.i2c_controllers { bus.endpoints(controller, &mut v); } }
        v
    }
    /// The SoC is to say which pins a transaction of its SPI controller drives, so that it
    /// reaches the slave whose select is low.
    fn uses_spi_pins(&self) -> bool { true }
    fn spi_exchange(&mut self, t: &SpiTransfer) -> Vec<u8> {
        self.spi_transfers += 1;
        let alive = self.alive();
        let mut rx = None;
        let mut edges = Vec::new();
        for bus in &mut self.spi {
            if rx.is_none() { rx = bus.exchange(t, alive); }
            bus.update_busy(&mut edges);
        }
        for (pin, level) in edges { self.edge(pin, level); }
        rx.unwrap_or_else(|| vec![0xff; t.rx_bits.div_ceil(8)])
    }

    fn i80_transfer(&mut self, t: &esp_soc::board::I80Transfer) {
        let alive = self.alive();
        for bus in &mut self.spi { if bus.exchange_i80(t, alive) { break; } }
    }
    /// The LCD controller's endless stream reaches a HUB75 matrix whose CLK is on its WR: each
    /// word is one clock, its data signals mapped to the panel's lines by the pins they reach.
    fn lcd_stream(&mut self, cycle: VirtualCycle, pins: &esp_soc::board::I80Pins, words: &[u16]) {
        if !self.alive().panel { return; }
        let Some(port) = &self.hub75 else { return };
        let clk = port.pins[chips::display::hub75::line::COUNT - 1];
        if clk >= 64 || pins.wr & (1u64 << clk) == 0 { return; }
        // which data signal each line hears
        let from: Vec<(u32, u16)> = port.pins[..chips::display::hub75::line::COUNT - 1].iter().enumerate()
            .filter_map(|(j, &pin)| pins.data.iter().position(|&p| p == pin && p != u8::MAX).map(|k| (k as u32, 1u16 << j))).collect();
        // a line no data signal reaches keeps the level its pin has as a GPIO
        let rest = port.levels & !from.iter().fold(0, |m, &(_, bit)| m | bit);
        let lines: Vec<u16> = words.iter().map(|&w| from.iter().fold(rest, |v, &(k, bit)| if w >> k & 1 != 0 { v | bit } else { v })).collect();
        port.panel.lock().unwrap().stream(self.ns(cycle), &lines);
    }
    fn lcd_stream_wanted(&mut self, cycle: VirtualCycle) -> bool {
        self.alive().panel && self.hub75.as_ref().is_some_and(|p| p.panel.lock().unwrap().wants_stream(self.ns(cycle)))
    }

    fn display(&self) -> Option<(u32, u32, Vec<u16>, u64)> {
        let alive = self.alive().panel;
        let blank = esp_periph::audit::mutated(esp_periph::audit::Mutation::DisplayBlank);
        let (w, h, frame) = self.with_shown(|p| {
            let sp = p.spec();
            let (w, h) = sp.shown();
            (w as u32, h as u32, if (alive || p.keeps_picture()) && !blank { p.frame() } else { vec![0; w * h] })
        })?;
        let (w, h, frame) = turned(w, h, frame, self.display_turns);
        Some((w, h, frame, self.display_version()))
    }
    fn display_frames(&self) -> u64 { self.with_shown(|p| p.status().frames).unwrap_or(0) }
    fn display_version(&self) -> u64 { self.with_shown(|p| p.version()).unwrap_or(0).wrapping_add(self.state_version << 32) }
    fn display_quiet_push(&self) -> bool { true }
    fn gram(&self) -> Option<(Vec<u16>, usize, usize)> { self.with_shown(|p| p.gram()) }
    fn coprocessor(&self) -> Option<esp_soc::coproc::CoprocessorWiring> { self.coprocessor.clone() }
    fn coprocessor_enable(&self) -> Option<bool> {
        self.coprocessor.as_ref().filter(|w| w.enable_pin == esp_soc::coproc::BOARD_ENABLE).map(|_| self.rails.powered && self.wiring.coprocessor_enable())
    }
    fn sd_cards(&self) -> Vec<(SdPins, Box<dyn esp_periph::sdmmc::SdCard + Send>)> {
        self.sd_host.iter().map(|(pins, slot)| (*pins, Box::new(SdHostCard { slot: slot.clone(), power: self.card_power.clone(), four_lines: pins.four_lines() }) as Box<dyn esp_periph::sdmmc::SdCard + Send>)).collect()
    }
    /// A DSI packet from the SoC's MIPI-DSI host: DCS and generic writes carry the command in
    /// their first byte and its parameters after it; reads return the panel's answer.
    fn dsi_packet(&mut self, dt: u8, payload: &[u8], read_len: usize) -> Vec<u8> {
        if !self.alive().panel { return Vec::new(); }
        let (cmd, params): (u8, &[u8]) = match dt & 0x3f {
            // short writes without and with one parameter (DCS 05h/15h, generic 03h/13h/23h)
            0x05 | 0x03 => (payload[0], &[]),
            0x15 | 0x13 | 0x23 => (payload[0], &payload[1..2]),
            // long writes (DCS 39h, generic 29h)
            0x39 | 0x29 if !payload.is_empty() => (payload[0], &payload[1..]),
            // reads: DCS 06h, generic 04h/14h/24h
            0x06 | 0x14 | 0x24 | 0x04 => (payload[0], &[]),
            _ => return Vec::new(),
        };
        let read = matches!(dt & 0x3f, 0x06 | 0x14 | 0x24 | 0x04);
        let mut answer = Vec::new();
        let mut send = |p: &mut dyn chips::display::Display| {
            p.set_dc(false); p.write_bits(&[cmd], 8);
            if read { answer = p.read_bits(8 * read_len); }
            else if !params.is_empty() { p.set_dc(true); p.write_bits(params, 8 * params.len()); }
            p.deselect();
        };
        if let Some(d) = &self.display_chip { send(&mut *d.lock().unwrap()); }
        answer
    }
    /// The SoC's RGB interface drives the panels that take their picture from it.
    fn lcd_frame(&mut self, w: u32, h: u32, rgb565: &[u8]) {
        if !self.alive().panel { return; }
        if let Some(p) = self.panel_mut() { p.rgb_frame(w, h, rgb565); }
        if let Some(d) = &self.display_chip { d.lock().unwrap().rgb_frame(w, h, rgb565); }
    }

    fn touch(&mut self, x: u16, y: u16, down: bool) {
        if esp_periph::audit::mutated(esp_periph::audit::Mutation::TouchDead) { return; }
        if let Some(t) = &self.touch { let (x, y) = t.panel_point(x as i64, y as i64); t.chip.lock().unwrap().touch(0, x, y, down); }
        // the interrupt may reach the SoC through another chip (an IO expander): the wiring says
        self.refresh();
    }

    /// A ladder's pad: the lowest voltage of the keys held on it (a key nearer ground wins, a
    /// guess for two at once), else its resting voltage.
    fn analog_levels(&self) -> Vec<(u8, f32)> {
        let mut v: Vec<(u8, f32)> = self.ladders.iter().map(|&(pin, idle)| {
            (pin, self.ladder_keys.iter().filter(|k| k.1 == pin && k.3).map(|k| k.2).fold(idle, f32::min))
        }).collect();
        if let Some(p) = &self.pmic {
            let st = p.lock().unwrap().status();
            let mv = if st.battery_present { st.battery_mv } else { 0.0 };
            for &(pin, ratio) in &self.battery_pads { v.push((pin, (mv / 1000.0) as f32 * ratio)); }
        }
        v.extend(self.wiring.analog());
        v
    }
    fn analog_changes(&mut self) -> Vec<(u8, f32)> {
        let now = self.wiring.analog();
        if now == self.analog { return Vec::new(); }
        let changed = now.iter().filter(|l| !self.analog.contains(l)).copied().collect();
        self.analog = now;
        changed
    }
    fn input_levels(&self) -> Vec<(u8, bool)> {
        // an open contact drives nothing (`contact`)
        let mut v: Vec<(u8, bool)> = self.keys.iter().filter(|k| k.expander.is_none() && k.down).map(|k| (k.pin, false)).collect();
        v.extend(self.boot_low.map(|pin| (pin, false)));
        for e in &self.encoders { v.extend([(e.clk, e.levels.0), (e.dt, e.levels.1)].into_iter().filter(|l| !l.1)); }
        if let Some(TouchPort { int_pin: Some(pin), int_level, .. }) = &self.touch { v.push((*pin, *int_level)); }
        for bus in &self.spi { bus.input_levels(&mut v); }
        v.extend(self.extra_inputs.iter().copied());
        v
    }
    fn take_edges(&mut self) -> Vec<BoardEdge> { std::mem::take(&mut self.edges) }

    fn advance_to(&mut self, cycle: u64) {
        // what a chip drives after firmware talked to it (a rail, a reset line, an interrupt)
        // follows at once, before what time brings: a touch panel's INT released by reading its
        // report, then pulled down by its next one, is two edges for the SoC, in that order
        let mut talked = false;
        for bus in &self.i2c { talked |= bus.take_touched(); }
        if talked { self.refresh(); }
        while self.next_step <= cycle { self.step_slow_parts(); }
        self.cycle = self.cycle.max(cycle);
        let now = self.ns(self.cycle);
        self.advance_encoders(now);
        let mut edges = Vec::new();
        let alive = self.alive();
        // displays with a refresh in progress (e-paper) drive BUSY as time passes
        for bus in &mut self.spi { bus.advance(now, &mut edges); bus.update_te(now, alive, &mut edges); }
        for (pin, level) in edges { self.edge(pin, level); }
        if let Some(d) = &self.display_chip { d.lock().unwrap().advance(now); }
    }
    fn powered(&self) -> bool { self.pmic.as_ref().is_none_or(|p| p.lock().unwrap().powered()) }
    /// When a part next acts by itself: the next step of those that keep time, an edge of a
    /// panel's TE line, the end of what holds BUSY, a transition of a knob being turned.
    fn next_deadline(&self) -> Option<u64> {
        // asked at every round: without anything under way the next step is all there is
        let alive = self.alive();
        if self.encoders.iter().all(|e| e.pending.is_empty()) && !self.spi.iter().any(|b| b.moves(alive)) { return Some(self.next_step); }
        let now = self.ns(self.cycle);
        let turning = self.encoders.iter().filter(|e| !e.pending.is_empty()).map(|e| e.next_ns.max(now + 1));
        let next = self.spi.iter().filter_map(|b| b.next_edge(now, alive)).chain(turning).min();
        Some(next.map_or(self.next_step, |ns| self.cycle_at_ns(ns).min(self.next_step)))
    }

    fn host_info(&self) -> String { self.info.to_json() }

    fn host_command(&mut self, cmd: &Json) -> Result<(), String> {
        let kind = cmd.get("t").and_then(Json::as_str).unwrap_or_default().to_string();
        if !BOARD_COMMANDS.contains(&kind.as_str()) { return Err(format!("unknown board command {kind:?}")); }
        check_command(&kind, cmd)?;
        let id: &'static str = &self.info.id;
        let no = move |part: &str| format!("{id} has no {part}");
        match kind.as_str() {
            // {"t":"power","usb":true,"bus5v":false}
            "power" => {
                let mut p = self.pmic.as_ref().ok_or_else(|| no("power chip"))?.lock().unwrap();
                if let Some(v) = flag(cmd, "usb") { p.set_usb(v); }
                if let Some(v) = flag(cmd, "bus5v") { p.set_bus5v(v); }
            }
            // {"t":"battery","present":true,"level":80}
            "battery" => {
                let mut p = self.pmic.as_ref().ok_or_else(|| no("power chip"))?.lock().unwrap();
                if let Some(v) = flag(cmd, "present") { p.set_battery_present(v); }
                if let Some(v) = cmd.get("level").and_then(Json::as_f64) { p.set_battery_level(v / 100.0); }
                if let Some(v) = cmd.get("temperature").and_then(Json::as_f64) { p.set_temperature(v); }
            }
            // {"t":"key","name":"power","down":true} — the power key, or a push key by its id
            // {"t":"encoder","name":"dial","steps":-1} — detents, clockwise when positive
            "encoder" | "key" if esp_periph::audit::mutated(esp_periph::audit::Mutation::KeysDead) => {}
            "encoder" => {
                let name = cmd.get("name").and_then(Json::as_str).unwrap_or_default().to_string();
                let steps = cmd.i64_or("steps", 1);
                if !self.turn_encoder(&name, steps) { return Err(format!("no encoder named {name:?} on {}", self.info.id)); }
            }
            "key" => {
                let name = cmd.get("name").and_then(Json::as_str).unwrap_or_default().to_string();
                let down = flag(cmd, "down").unwrap_or(false);
                if !self.set_key(&name, down) {
                    match (&self.pmic, name.as_str()) {
                        (Some(p), "power") => { p.lock().unwrap().key(down); self.state_version += 1; }
                        _ => return Err(format!("no key named {name:?} on {}", self.info.id)),
                    }
                }
            }
            // {"t":"imu","accel":[x,y,z],"gyro":[x,y,z],"temperature":28} — g and degrees per second
            "imu" => {
                let mut c = self.imu.as_ref().ok_or_else(|| no("motion sensor"))?.lock().unwrap();
                let mut m = c.motion();
                if let Some(a) = vec3(cmd, "accel") { m.accel_g = a; }
                if let Some(g) = vec3(cmd, "gyro") { m.gyro_dps = g; }
                if let Some(t) = cmd.get("temperature").and_then(Json::as_f64) { m.temperature = t as f32; }
                c.set_motion(m);
            }
            // {"t":"touch","id":1,"x":160,"y":120,"down":true} — a second finger; the first also arrives as plain touch
            "touch" if esp_periph::audit::mutated(esp_periph::audit::Mutation::TouchDead) => {}
            "touch" => {
                let t = self.touch.as_ref().ok_or_else(|| no("touch panel"))?;
                let id = cmd.i64_or("id", 0).clamp(0, 1) as usize;
                let (x, y) = t.panel_point(cmd.i64_or("x", 0), cmd.i64_or("y", 0));
                t.chip.lock().unwrap().touch(id, x, y, flag(cmd, "down").unwrap_or(false));
            }
            // {"t":"env","temperature":23,"humidity":45,"pressure":1013.25,"gas":50} — °C, %RH, hPa, kΩ
            "env" => {
                let mut c = self.env.as_ref().ok_or_else(|| no("environment sensor"))?.lock().unwrap();
                let mut e: Environment = c.environment();
                if let Some(v) = cmd.get("temperature").and_then(Json::as_f64) { e.temperature = v as f32; }
                if let Some(v) = cmd.get("humidity").and_then(Json::as_f64) { e.humidity = v.clamp(0.0, 100.0) as f32; }
                if let Some(v) = cmd.get("pressure").and_then(Json::as_f64) { e.pressure = v as f32; }
                if let Some(v) = cmd.get("gas").and_then(Json::as_f64) { e.gas = v as f32; }
                c.set_environment(e);
                self.state_version += 1;
            }
            // {"t":"light","lux":300,"infrared":0.2,"proximity":0} — lux, shares 0..1
            "light" => {
                let mut c = self.light.as_ref().ok_or_else(|| no("light sensor"))?.lock().unwrap();
                let mut l: Light = c.light();
                if let Some(v) = cmd.get("lux").and_then(Json::as_f64) { l.lux = v.max(0.0) as f32; }
                if let Some(v) = cmd.get("infrared").and_then(Json::as_f64) { l.infrared = v.clamp(0.0, 1.0) as f32; }
                if let Some(v) = cmd.get("proximity").and_then(Json::as_f64) { l.proximity = v.clamp(0.0, 1.0) as f32; }
                c.set_light(l);
                self.state_version += 1;
            }
            // {"t":"mag","field":[20,0,-40]} — µT in the chip's axes
            "mag" => {
                let f = vec3(cmd, "field").ok_or("mag needs field")?;
                self.mag.as_ref().ok_or_else(|| no("magnetometer"))?.lock().unwrap().set_field(f);
                self.state_version += 1;
            }
            // {"t":"rtc","unix":1765200000}
            "rtc" => { let unix = cmd.get("unix").and_then(Json::as_i64).ok_or("rtc needs unix")?; self.rtc.as_ref().ok_or_else(|| no("clock"))?.lock().unwrap().set_unix(unix); }
            // {"t":"sd","action":"eject"} / {"t":"sd","action":"insert","megabytes":64} / {"t":"sd","action":"insert","path":"card.img"}
            "sd" => {
                let action = cmd.get("action").and_then(Json::as_str).unwrap_or_default().to_string();
                let card = match action.as_str() {
                    "eject" => None,
                    "insert" => Some(match cmd.get("path").and_then(Json::as_str) {
                        Some(path) => SdCard::from_file(path, flag(cmd, "read_only").unwrap_or(false)).map_err(|e| format!("{path}: {e}"))?,
                        None => SdCard::formatted(cmd.i64_or("megabytes", 64).clamp(8, 2000) as u32),
                    }),
                    other => return Err(format!("sd: unknown action {other:?}")),
                };
                *self.card_slot().ok_or_else(|| no("card slot"))?.lock().unwrap() = card;
                self.state_version += 1;
            }
            // {"t":"lcd","variant":"ILI9342E"} — which controller the panel carries
            "lcd" => {
                let name = cmd.get("variant").and_then(Json::as_str).unwrap_or_default();
                let spec = panel::spec_named(name).filter(|s| self.info.panels.iter().any(|p| p.eq_ignore_ascii_case(s.name)))
                    .ok_or_else(|| format!("lcd: {} was not built with a {name:?} (it has: {})", self.info.id, self.info.panels.join(", ")))?;
                let p = self.panel_mut().ok_or("no display")?;
                // a variant of the same controller keeps what its RAM holds
                let before = p.gram();
                *p = panel::build(spec);
                if (before.1, before.2) == (spec.mem_width, spec.mem_height) && spec.controller == chips::display::Controller::Dcs {
                    let mut fresh = chips::display::Panel::new(spec);
                    fresh.gram = before.0;
                    *p = Box::new(fresh);
                }
            }
            // {"t":"camera","source":"test"} / {"t":"camera","source":"image","path":"scene.ppm"}
            "camera" => {
                let cam = self.camera.as_mut().ok_or_else(|| no("camera"))?;
                match cmd.get("source").and_then(Json::as_str).unwrap_or("test") {
                    "test" => cam.set_test_card(),
                    "image" => {
                        let path = cmd.get("path").and_then(Json::as_str).ok_or("camera: an image source needs a path")?;
                        let p = esp_soc::picture::load(path)?;
                        cam.show(chips::camera::Image::new(p.w, p.h, p.rgb).ok_or("camera: bad picture")?, false);
                    }
                    other => return Err(format!("camera: unknown source {other:?}")),
                }
            }
            other => return Err(format!("board command {other:?} is listed but not handled")),
        }
        self.refresh();
        Ok(())
    }
    fn host_blob(&mut self, kind: &str, data: Vec<u8>) -> Result<(), String> {
        match kind {
            "sd" => {
                if data.len() < 1 << 20 { return Err("a card image is at least 1 MiB".into()); }
                let mut data = data;
                data.resize(data.len().div_ceil(sdcard::BLOCK) * sdcard::BLOCK, 0);
                let id: &'static str = &self.info.id;
                *self.card_slot().ok_or_else(|| format!("{id} has no card slot"))?.lock().unwrap() = Some(SdCard::new(sdcard::Backing::Memory(data)));
                self.state_version += 1;
                Ok(())
            }
            "camera" => {
                let (image, live) = camera::parse_picture(&data)?;
                let id: &'static str = &self.info.id;
                self.camera.as_mut().ok_or_else(|| format!("{id} has no camera"))?.show(image, live);
                Ok(())
            }
            other => Err(format!("this board takes no {other}")),
        }
    }
    fn host_blob_get(&mut self, kind: &str) -> Option<Vec<u8>> {
        let slot = self.card_slot().filter(|_| kind == "sd")?;
        let card = slot.lock().unwrap();
        match card.as_ref() {
            Some(SdCard { backing: sdcard::Backing::Memory(image), .. }) => Some(image.clone()),
            _ => None,
        }
    }

    /// Members of the state object: only the parts this board has appear.
    fn host_state(&self) -> String {
        let r = &self.rails;
        let mut s = format!("\"revision\":\"{}\",\"backlight\":{:.3}", self.info.id, if r.powered { r.backlight } else { 0.0 });
        let outputs: Vec<String> = r.outputs.iter().map(|(name, v)| format!("\"{name}\":{:.3}", if r.powered { *v } else { 0.0 })).collect();
        s += &format!(",\"outputs\":{{{}}}", outputs.join(","));
        if let Some(p) = &self.pmic {
            let p = p.lock().unwrap().status();
            s += &format!(concat!(",\"power\":{{\"chip\":\"{}\",\"on\":{},\"usb\":{},\"bus5v\":{},\"ext5v\":{},\"load_ma\":{:.0}}}",
                                  ",\"battery\":{{\"present\":{},\"level\":{:.1},\"mv\":{:.0},\"charging\":{},\"charge_ma\":{:.0},\"discharge_ma\":{:.0}}}"),
                          p.chip, p.on, p.usb, p.bus5v, p.boost, p.load_ma, p.battery_present, p.level * 100.0, p.battery_mv, p.charging, p.charge_ma, p.discharge_ma);
        }
        if let Some((name, st, busy)) = self.with_shown(|p| (p.spec().name, p.status(), p.busy())) {
            s += &format!(",\"lcd\":{{\"variant\":\"{}\",\"supplied\":{},\"reset\":{},\"on\":{},\"sleeping\":{},\"frames\":{}", name, r.panel_power, r.panel_reset, st.on, st.sleeping, st.frames);
            if let Some(b) = busy { s += &format!(",\"busy\":{b}"); }
            s += "}";
        }
        if let Some(t) = &self.touch {
            let touches: Vec<String> = t.chip.lock().unwrap().touches().iter().map(|&(id, x, y)| { let (x, y) = t.display_point(x, y); format!("{{\"id\":{id},\"x\":{x},\"y\":{y}}}") }).collect();
            s += &format!(",\"touch\":[{}]", touches.join(","));
        }
        if !self.keys.is_empty() || !self.ladder_keys.is_empty() {
            let keys: Vec<String> = self.keys.iter().map(|k| format!("\"{}\":{}", k.id, k.down))
                .chain(self.ladder_keys.iter().map(|k| format!("\"{}\":{}", k.0, k.3))).collect();
            s += &format!(",\"keys\":{{{}}}", keys.join(","));
        }
        if let Some(slot) = self.card_slot() {
            match slot.lock().unwrap().as_ref() {
                Some(c) => s += &format!(",\"sd\":{{\"present\":true,\"bytes\":{},\"reads\":{},\"writes\":{}}}", c.size_bytes(), c.blocks_read, c.blocks_written),
                None => s += ",\"sd\":{\"present\":false}",
            }
        }
        if let Some(c) = &self.rtc { s += &format!(",\"rtc\":{}", c.lock().unwrap().unix()); }
        if let Some(c) = &self.camera { s += &format!(",\"camera\":{{{}}}", c.state()); }
        if let Some(c) = &self.imu {
            let m: Motion = c.lock().unwrap().motion();
            s += &format!(",\"imu\":{{\"accel\":[{:.3},{:.3},{:.3}],\"gyro\":[{:.2},{:.2},{:.2}]}}", m.accel_g[0], m.accel_g[1], m.accel_g[2], m.gyro_dps[0], m.gyro_dps[1], m.gyro_dps[2]);
        }
        if let Some(c) = &self.env {
            let e = c.lock().unwrap().environment();
            s += &format!(",\"env\":{{\"temperature\":{:.2},\"humidity\":{:.1},\"pressure\":{:.2},\"gas\":{:.1}}}", e.temperature, e.humidity, e.pressure, e.gas);
        }
        if let Some(c) = &self.light {
            let l = c.lock().unwrap().light();
            s += &format!(",\"light\":{{\"lux\":{:.1},\"infrared\":{:.2},\"proximity\":{:.2}}}", l.lux, l.infrared, l.proximity);
        }
        if let Some(c) = &self.mag {
            let f = c.lock().unwrap().field();
            s += &format!(",\"mag\":[{:.2},{:.2},{:.2}]", f[0], f[1], f[2]);
        }
        if !self.strips.is_empty() {
            let strips: Vec<String> = self.strips.iter().map(|sp| format!("\"{}\":[{}]", sp.id, sp.strip.leds.iter().map(|c| format!("[{},{},{}]", c[0], c[1], c[2])).collect::<Vec<_>>().join(","))).collect();
            s += &format!(",\"leds\":{{{}}}", strips.join(","));
        }
        s
    }

    fn report(&self) -> String {
        let mut s = format!("[emu] {}: {} SPI transfers, {} pin events", self.info.id, self.spi_transfers, self.gpio_events);
        if let Some(line) = self.with_shown(|p| format!("{}: {}", p.spec().name, p.report())) {
            s += &format!("\n[emu] lcd {line}; power {} reset {} backlight {:.0}%", self.rails.panel_power, self.rails.panel_reset, self.rails.backlight * 100.0);
        }
        if let Some(p) = &self.pmic { let st = p.lock().unwrap().status(); s += &format!("\n[emu] {}: {}, battery {:.0}% {:.0} mV, load {:.0} mA", st.chip, if st.on { "on" } else { "off" }, st.level * 100.0, st.battery_mv, st.load_ma); }
        for bus in &self.i2c { s += &format!("\n[emu] i2c on {}/{}: chips at {:02x?}, {} bit-banged transactions", bus.sda, bus.scl, bus.addresses(), bus.soft_transactions()); }
        if let Some(slot) = self.card_slot() {
            if let Some(c) = slot.lock().unwrap().as_ref() { s += &format!("\n[emu] sd: {} commands, {} blocks read, {} written{}", c.commands, c.blocks_read, c.blocks_written, if c.spi_mode() { " (SPI mode)" } else { "" }); }
        }
        for sp in &self.strips { s += &format!("\n[emu] leds {}: {} refreshes", sp.id, sp.strip.frames); }
        for p in &self.audio_in { if p.frames > 0 { s += &format!("\n[emu] audio in on GPIO{}: {} frames, {}", p.pin, p.frames, level(p.peak)); } }
        for p in &self.audio_out { if p.frames > 0 { s += &format!("\n[emu] audio out on GPIO{}: {} samples, {}", p.pin, p.frames, level(p.peak)); } }
        let pwm: Vec<String> = self.lines.pwm.iter().enumerate().filter_map(|(pin, p)| p.map(|(hz, duty)| format!("GPIO{pin} {hz:.0} Hz {:.1}%", duty * 100.0))).collect();
        if !pwm.is_empty() { s += &format!("\n[emu] pwm: {}", pwm.join(", ")); }
        if let Some(c) = &self.camera { s += &format!("\n[emu] camera {}: {} frames", c.chip.lock().unwrap().chip(), c.frames); }
        for u in &self.uarts { s += &format!("\n[emu] uart on GPIO{}/{}: {}; {} bytes heard, {} sent", u.soc_tx, u.soc_rx, u.part.lock().unwrap().summary(), u.heard, u.sent); }
        if let Some(u) = &self.usb { s += &format!("\n[emu] usb: {}", u.lock().unwrap().summary()); }
        s
    }
    /// What the parts the board counts itself handled (the I2C chips, SPI devices and USB part
    /// are counted as transfers reach them): a panel that was switched on or drawn to, a card
    /// that took commands, a UART part that heard or sent, an audio part that moved samples, a
    /// camera that delivered frames.
    fn coverage(&self) -> Vec<(String, u64)> {
        let mut v = Vec::new();
        let mut panel = |p: &dyn Display| {
            let st = p.status();
            if st.on || st.frames > 0 || st.pixels_written > 0 { v.push((format!("panel:{}", p.spec().name), st.frames.max(1))); }
        };
        for bus in &self.spi { for s in &bus.slaves { if let spi::SpiSlave::Panel(p) = s { panel(&*p.panel); } } }
        if let Some(d) = &self.display_chip { panel(&*d.lock().unwrap()); }
        if let Some(h) = &self.hub75 { panel(&*h.panel.lock().unwrap()); }
        let mut cards: Vec<CardSlot> = self.spi.iter().filter_map(|b| b.card_slot().cloned()).collect();
        cards.extend(self.sd_host.iter().map(|(_, slot)| slot.clone()));
        cards.sort_by_key(|c| Arc::as_ptr(c) as usize);
        cards.dedup_by_key(|c| Arc::as_ptr(c) as usize);
        for slot in cards {
            if let Some(c) = slot.lock().unwrap().as_ref() { if c.commands > 0 { v.push((std::any::type_name::<SdCard>().to_string(), c.commands)); } }
        }
        for u in &self.uarts { if u.heard + u.sent > 0 { v.push((self.type_of(&u.part).to_string(), u.heard + u.sent)); } }
        for p in &self.audio_in { if p.frames > 0 { v.push((self.type_of(&p.chip).to_string(), p.frames)); } }
        for p in &self.audio_out { if p.frames > 0 { v.push((self.type_of(&p.chip).to_string(), p.frames)); } }
        if let Some(c) = &self.camera { if c.frames > 0 { v.push((self.type_of(&c.chip).to_string(), c.frames)); } }
        // LED strings take their colours from the RMT's bit stream: the strip's controller model
        for s in &self.strips { if s.strip.frames > 0 { v.push((std::any::type_name::<Strip>().to_string(), s.strip.frames)); } }
        v
    }
    fn serial_ports(&self) -> Vec<SerialPort> {
        self.serial_connectors().map(|p| SerialPort { id: p.port, link: match p.kind { UsbKind::Bridge => SerialLink::Uart(p.uart), _ => SerialLink::Usb } }).collect()
    }
    fn serial_lines(&mut self, port: usize, dtr: bool, rts: bool, boot: Option<u8>) -> bool {
        if !self.serial_connectors().nth(port).is_some_and(|p| p.auto_reset) { return false; }
        // each transistor's emitter is on the other line: with both asserted, or neither, none conducts
        let (en_low, boot_low) = (rts && !dtr, dtr && !rts);
        if let Some(pin) = boot {
            self.boot_low = boot_low.then_some(pin);
            self.contact(pin, boot_low);
        }
        en_low
    }
    fn uses_uart_pins(&self) -> bool { !self.uarts.is_empty() }
    fn uart_tx(&mut self, cycle: VirtualCycle, route: esp_soc::uart::UartRoute, byte: u8) {
        self.cycle = self.cycle.max(cycle);
        let now = self.ns(cycle) / 1000;
        for u in &mut self.uarts {
            if route.transmits_on(u.soc_tx) { u.heard += 1; u.part.lock().unwrap().receive(byte, route.baud, now); }
        }
        self.follow_uart_lines(now);
    }
    fn uart_rx(&mut self, cycle: VirtualCycle) -> Vec<esp_soc::uart::UartInput> {
        let now = self.ns(cycle) / 1000;
        let mut out = Vec::new();
        for u in &mut self.uarts {
            if let Some((baud, data)) = u.part.lock().unwrap().transmit(now) {
                u.sent += data.len() as u64;
                out.push(esp_soc::uart::UartInput::new(u.soc_rx, baud, data));
            }
        }
        self.follow_uart_lines(now);
        out
    }
    fn networks(&mut self, f: &mut dyn FnMut(&mut world::net::VirtualNet)) {
        for u in &self.uarts { if let Some(n) = u.part.lock().unwrap().network() { f(n); } }
        if let Some(u) = &self.usb { if let Some(n) = u.lock().unwrap().network() { f(n); } }
    }
    fn usb_device(&self) -> Option<Box<dyn esp_periph::UsbPort + Send>> {
        self.usb.as_ref().map(|u| Box::new(UsbWires(u.clone(), self.type_of(u))) as Box<dyn esp_periph::UsbPort + Send>)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chips::motion::bmm150::Bmm150;
    use chips::sensor::{ltr553::{self, Ltr553}, shtc3::{self, Shtc3}};
    use esp_soc::json::parse_json;

    #[test]
    fn quarter_turns() {
        // 3 × 2: a b c / d e f
        let f = vec![1, 2, 3, 4, 5, 6];
        assert_eq!(turned(3, 2, f.clone(), 1), (2, 3, vec![4, 1, 5, 2, 6, 3]), "clockwise: d a / e b / f c");
        assert_eq!(turned(3, 2, f.clone(), 3), (2, 3, vec![3, 6, 2, 5, 1, 4]), "anticlockwise: c f / b e / a d");
        assert_eq!(turned(3, 2, f.clone(), 2), (3, 2, vec![6, 5, 4, 3, 2, 1]));
    }

    #[test]
    fn touch_mount_round_trip() {
        let mut t = TouchPort { chip: shared(chips::touch::tt21100::Tt21100::new()), int_pin: None, width: 240, height: 320, int_level: true, mount: TouchMount::default() };
        t.mount = TouchMount { swap_xy: true, mirror_x: false, mirror_y: true };
        for (x, y) in [(0, 0), (319, 239), (10, 200)] { let (px, py) = t.panel_point(x, y); assert!(px < 240 && py < 320); assert_eq!(t.display_point(px, py), (x as u16, y as u16)); }
    }


    /// Board time counts in the cycles of the SoC that runs the board: an encoder's next
    /// transition is the same nanoseconds away on a 160, 240 and 360 MHz SoC.
    #[test]
    fn board_time_counts_in_the_socs_cycles() {
        let family: &'static Family = Box::leak(Box::new(Family::parse(TOML).unwrap()));
        for hz in [160_000_000u64, 240_000_000, 360_000_000] {
            let mut b = Board::new(&family.devices[0], AlwaysOn).with_encoder("knob", 1, 2).ready();
            b.set_time_base(hz);
            assert_eq!(b.cycles_per_second(), hz);
            assert!(b.turn_encoder("knob", 1));
            b.advance_to(0);
            while b.edges.len() < 2 { let at = b.next_deadline().unwrap(); b.advance_to(at); }
            assert_eq!(b.edges[1].cycle - b.edges[0].cycle, ENCODER_PHASE_NS * hz / 1_000_000_000, "{hz}");
        }
    }

    /// Every listed board command reaches its handler: a board without the part says so, none
    /// is refused as unknown or unhandled.
    #[test]
    fn every_listed_board_command_is_handled() {
        let family: &'static Family = Box::leak(Box::new(Family::parse(TOML).unwrap()));
        let mut b = Board::new(&family.devices[0], AlwaysOn).ready();
        for kind in BOARD_COMMANDS {
            let r = b.host_command(&parse_json(&format!(r#"{{"t":"{kind}"}}"#)).unwrap());
            assert!(!r.as_ref().is_err_and(|e| e.contains("unknown board command") || e.contains("not handled")), "{kind}: {r:?}");
        }
        assert_eq!(b.host_command(&parse_json(r#"{"t":"fly"}"#).unwrap()), Err("unknown board command \"fly\"".into()));
    }

    const TOML: &str = r##"
[[device]]
id = "test-board"
title = "Test"
summary = "sensors"
parts = ["env", "light", "mag"]
chip = { soc = "esp32", package = "ESP32", flash_mb = 4, psram_mb = 0 }
look = { width = 10.0, height = 10.0, corner = 1.0, color = "#000", screen = [0.0, 0.0, 1.0, 1.0], pixels = [1, 1] }
"##;

    /// A chip whose paths are what the test sets.
    #[derive(emu_snap::Snap)]
    struct Fixed(chips::audio::Path, chips::audio::Path);
    impl chips::audio::AudioChip for Fixed {
        fn playback(&self) -> chips::audio::Path { self.0 }
        fn capture(&self) -> chips::audio::Path { self.1 }
    }
    fn live(route: [chips::audio::Src; 2]) -> chips::audio::Path {
        chips::audio::Path { on: true, muted: false, gain_db: [0.0; 2], route, port: chips::audio::Port::I2S16 }
    }
    use chips::audio::Src;

    // The echo references the devices wire, one test per pattern: what the board plays on the
    // output line reaches the reference input of the part on the input line, frame for frame.
    #[test]
    fn mic3_of_an_es7210_hears_the_codec_s_output_before_the_amplifier() {
        use chips::audio::es7210::{Es7210, MIC3};
        use esp_periph::i2c::I2cDevice;
        let family: &'static Family = Box::leak(Box::new(Family::parse(TOML).unwrap()));
        let adc = shared(Es7210::new());
        {   // 16-bit TDM, the four ADCs powered (esp_codec_dev's es7210 open and enable), MIC3 at the
            // 6 dB that make up for 1 V rms into an ADC of 2 V
            let mut c = adc.lock().unwrap();
            for (r, v) in [(0x00, 0xff), (0x12, 0x02), (0x11, 0x60), (0x43, 0x1a), (0x44, 0x1a), (0x45, 0x12), (0x46, 0x1a),
                           (0x47, 0x08), (0x48, 0x08), (0x49, 0x08), (0x4a, 0x08), (0x4b, 0x0f), (0x4c, 0x0f), (0x00, 0x41)] {
                c.start(false); c.write(r); c.write(v); c.stop();
            }
        }
        // the codec's DAC (always on here) and an amplifier whose CTRL stays low
        let dac = shared(Fixed(live([Src::Left, Src::Zero]), chips::audio::Path::OFF));
        let pa = shared(chips::audio::ns4150b::Ns4150b::new());
        let mut b = Board::new(&family.devices[0], AlwaysOn).with_audio_in(10, &adc).with_audio_chip_out_then(11, &dac, &pa)
            .with_audio_reference(10, 11, MIC3, (0.0, f32::INFINITY)).ready();
        assert_eq!(b.audio_references(), [(10, 11, MIC3)]);
        let mut played = [1000i16, 0, -2000, 0];
        b.i2s_output(11, 16_000, 2, &mut played);
        assert_eq!(played, [0; 4], "the speaker is silent");
        let heard = b.i2s_input(10, 16_000, 4, 3).unwrap();
        assert_eq!(heard.chunks(4).map(|f| f[1]).collect::<Vec<_>>(), [1000, -2000, 0], "slot 1 (MIC3) carries the DAC, then silence");
        assert!(heard.chunks(4).all(|f| [f[0], f[2], f[3]].iter().all(|v| v.abs() < 20)), "the microphones hear their own noise");
    }

    #[test]
    fn an_i2s_amplifier_alone_is_its_own_tap() {
        // the CoreS3's pattern: the AW88298's speaker output into the ES7210's MIC3
        let family: &'static Family = Box::leak(Box::new(Family::parse(TOML).unwrap()));
        let amp = shared(Fixed(live([Src::Right, Src::Zero]), chips::audio::Path::OFF));
        let codec = shared(Fixed(chips::audio::Path::OFF, live([Src::Left, Src::Right])));
        let mut b = Board::new(&family.devices[0], AlwaysOn).with_audio_chip_in(10, &codec).with_audio_chip_out(11, &amp)
            .with_audio_reference(10, 11, 2, (0.0, f32::INFINITY)).ready();
        let mut played = [5, 700, 5, -700];
        b.i2s_output(11, 16_000, 2, &mut played);
        let heard = b.i2s_input(10, 16_000, 2, 2).unwrap();
        assert_eq!([heard[1], heard[3]], [700, -700], "the right input of a stereo codec");
    }

    #[test]
    fn a_codec_on_both_lines_loops_its_own_playback_back() {
        // the ES8311 with register 0x44 = 0x58: ADC left, DAC on the right slot
        let family: &'static Family = Box::leak(Box::new(Family::parse(TOML).unwrap()));
        let codec = shared(Fixed(live([Src::Left, Src::Zero]), live([Src::Left, Src::Echo(0)])));
        let mut b = Board::new(&family.devices[0], AlwaysOn).with_audio_chip_in(10, &codec).with_audio_chip_out(11, &codec).ready();
        assert_eq!(b.audio_references(), [(10, 11, 0)], "no inputs wired: the chip's own loopback");
        let mut played = [1234, 0];
        b.i2s_output(11, 16_000, 2, &mut played);
        assert_eq!(b.i2s_input(10, 16_000, 2, 1).unwrap(), [0, 1234]);
        let mut silent = Board::new(&family.devices[0], AlwaysOn).with_audio_chip_in(10, &codec).ready();
        assert!(silent.audio_references().is_empty());
        assert_eq!(silent.i2s_input(10, 16_000, 2, 1).unwrap(), [0, 0]);
    }

    /// A touch panel's INT released by the read of its report and pulled down by its next report
    /// within the same catch-up of the board: the SoC sees both edges, rise first.
    #[test]
    fn an_interrupt_released_and_raised_again_in_one_step_reaches_the_soc_as_two_edges() {
        use chips::touch::st7123::{St7123, Variant};
        let family: &'static Family = Box::leak(Box::new(Family::parse(TOML).unwrap()));
        let chip = shared(St7123::new(Variant::St7123, 720, 1280));
        let mut b = Board::new(&family.devices[0], AlwaysOn).with_i2c(I2cBus::new(1, 2).chip(0x55, &chip)).with_touch(&chip, Some(23), 720, 1280).ready();
        let mut devices = b.i2c_devices();
        let (_, _, dev) = devices.iter_mut().find(|d| d.1 == 0x55).unwrap();
        let ms = b.cycles_per_second() / 1000;
        b.touch(100, 100, true);
        b.advance_to(2 * ms);
        assert_eq!(b.take_edges().into_iter().filter(|e| e.pin == 23).map(|e| e.level).collect::<Vec<_>>(), [false], "the first report");
        // the firmware reads the report to its end, and the chip's next scan is due before the board looks again
        dev.start(false); dev.write(0x00); dev.write(0x10); dev.start(true);
        for _ in 0..74 { dev.read(); }
        dev.stop();
        b.advance_to(14 * ms);
        assert_eq!(b.take_edges().into_iter().filter(|e| e.pin == 23).map(|e| e.level).collect::<Vec<_>>(), [true, false]);
    }

    #[test]
    fn a_turn_from_the_page_plays_a_quadrature_cycle_in_time() {
        let family: &'static Family = Box::leak(Box::new(Family::parse(TOML).unwrap()));
        let mut b = Board::new(&family.devices[0], AlwaysOn).with_encoder("dial", 40, 41).ready();
        assert_eq!(b.encoder(), Some((40, 41)));
        assert!(!b.input_levels().iter().any(|l| l.0 >= 40) && b.board_pulls().0 == 3 << 40, "open at a detent: pulled up");
        b.host_command(&parse_json(r#"{"t":"encoder","name":"dial","steps":-1}"#).unwrap()).unwrap();
        let mut seen = Vec::new();
        for _ in 0..40 {
            let at = b.next_deadline().unwrap();
            b.advance_to(at);
            seen.extend(b.take_edges().into_iter().filter(|e| e.pin >= 40).map(|e| (e.pin, e.level)));
            seen.extend(b.released_inputs().into_iter().map(|p| (p, true)));
        }
        assert_eq!(seen, vec![(41, false), (40, false), (41, true), (40, true)], "counter-clockwise: DT leads");
        assert!(b.host_command(&parse_json(r#"{"t":"encoder","name":"wheel","steps":1}"#).unwrap()).is_err());
    }

    /// What a supply or a reset takes with it, and what the shared parts make of their numbers:
    /// each of these was a fault no check noticed.
    #[test]
    fn supplies_and_resets_take_the_panel_and_the_card_with_them() {
        const PIN: u8 = 21;
        #[derive(emu_snap::Snap)]
        struct Switched;
        impl Wiring for Switched {
            fn rails(&self, l: &Lines) -> Rails { let on = l.driven(PIN) != Some(false); Rails { panel_power: on, card_power: on, ..Rails::default() } }
        }
        let family: &'static Family = Box::leak(Box::new(Family::parse(TOML).unwrap()));
        let bus = SpiBus::new(11, 12, None).panel(chips::display::ILI9342C, 5, spi::NO_PIN).card(6, Some(SdCard::formatted(8)));
        let mut b = Board::new(&family.devices[0], Switched).with_spi(bus).ready();
        b.panel_mut().unwrap().set_dc(false);
        for c in [0x11, 0x29] { b.panel_mut().unwrap().write_bits(&[c], 8); }
        let card = |b: &Board| b.card_slot().unwrap().lock().unwrap().as_ref().unwrap().spi_mode();
        // CMD0 with its CRC, and a byte for the answer
        { let slot = b.card_slot().unwrap(); let mut c = slot.lock().unwrap(); for x in [0x40, 0, 0, 0, 0, 0x95, 0xff, 0xff] { c.as_mut().unwrap().xfer(x); } }
        assert!(b.panel().unwrap().status().on && card(&b));
        b.gpio_output_at(1, &[(PIN, false)], 1 << PIN, 0);
        b.gpio_output_at(2, &[(PIN, true)], 1 << PIN, 1 << PIN);
        assert!(!b.panel().unwrap().status().on, "the panel starts over");
        assert!(!card(&b), "and the card: in SD mode");
    }

    #[test]
    fn the_clock_and_the_battery_pad_keep_their_measure() {
        let family: &'static Family = Box::leak(Box::new(Family::parse(TOML).unwrap()));
        let rtc = shared(chips::rtc::bm8563::Bm8563::new());
        let mut b = Board::new(&family.devices[0], AlwaysOn).with_rtc(&rtc).with_battery_divider(10, 0.5).ready();
        let start = rtc.lock().unwrap().unix();
        b.advance_to(100 * b.cycles_per_second());
        assert_eq!(rtc.lock().unwrap().unix() - start, 100);
        let mv = b.pmic.as_ref().unwrap().lock().unwrap().status().battery_mv;
        assert!(matches!(b.analog_levels()[..], [(10, v)] if (v as f64 - mv / 2000.0).abs() < 1e-3), "{:?} of {mv} mV", b.analog_levels());
    }

    /// A master that toggles the I2C pins itself reaches the chips: start, an address, its
    /// acknowledge on SDA.
    #[test]
    fn a_bit_banged_address_is_acknowledged_on_the_pins() {
        let family: &'static Family = Box::leak(Box::new(Family::parse(TOML).unwrap()));
        let rtc = shared(chips::rtc::bm8563::Bm8563::new());
        let mut b = Board::new(&family.devices[0], AlwaysOn).with_i2c(I2cBus::new(1, 2).chip(0x51, &rtc)).ready();
        let ack = |b: &mut Board, addr: u8| {
            // open drain: a line is driven low or let go
            let mut set = |scl: bool, sda: bool| b.gpio_output_at(b.cycle + 1, &[], (!sda as u64) << 1 | (!scl as u64) << 2, 0);
            set(true, true); set(true, false); set(false, false);
            for i in 0..8 { let bit = (addr << 1) >> (7 - i) & 1 != 0; set(false, bit); set(true, bit); set(false, bit); }
            set(false, true); set(true, true);
            let low = b.take_edges().iter().any(|e| e.pin == 1 && !e.level);
            let mut set = |scl: bool, sda: bool| b.gpio_output_at(b.cycle + 1, &[], (!sda as u64) << 1 | (!scl as u64) << 2, 0);
            set(false, false); set(true, false); set(true, true);
            low
        };
        assert!(ack(&mut b, 0x51));
        b.take_edges();
        assert!(!ack(&mut b, 0x52));
    }

    /// A key is a contact to ground: closed it wins over any output, open it drives nothing.
    #[test]
    fn an_open_key_leaves_its_pin_to_the_firmware() {
        let family: &'static Family = Box::leak(Box::new(Family::parse(TOML).unwrap()));
        let mut b = Board::new(&family.devices[0], AlwaysOn).with_key("boot", 0).with_key("down", 4).with_pull(4, false).ready();
        assert!(b.input_levels().is_empty());
        assert_eq!(b.board_pulls(), (1, 1 << 4), "a pull-up unless the board says otherwise");
        let mut key = |down: bool| { b.host_command(&parse_json(&format!(r#"{{"t":"key","name":"boot","down":{down}}}"#)).unwrap()).unwrap();
                                     (b.input_levels(), b.take_edges().iter().map(|e| (e.pin, e.level)).collect::<Vec<_>>(), b.released_inputs()) };
        assert_eq!(key(true), (vec![(0, false)], vec![(0, false)], vec![]));
        assert_eq!(key(false), (vec![], vec![], vec![0]));
        // let go and pressed again before anyone looked: it is pressed
        b.set_key("boot", true); b.set_key("boot", false); b.set_key("boot", true);
        assert_eq!(b.take_edges().last().map(|e| (e.pin, e.level)), Some((0, false)));
        assert!(b.released_inputs().is_empty());
    }

    #[test]
    fn a_mirrored_or_swapped_touch_panel_reports_in_its_own_axes() {
        let family: &'static Family = Box::leak(Box::new(Family::parse(TOML).unwrap()));
        let port = |mount| { let b = Board::new(&family.devices[0], AlwaysOn).with_touch(&shared(chips::touch::cst816::Cst816::new(chips::touch::cst816::Variant::Cst816s)), None, 100, 200).touch_mounted(mount); b.touch.unwrap() };
        assert_eq!(port(TouchMount::default()).panel_point(10, 20), (10, 20));
        assert_eq!(port(TouchMount { mirror_x: true, mirror_y: true, ..Default::default() }).panel_point(10, 20), (89, 179));
        // esp_lcd_touch mirrors the panel's X, then swaps: display (20, 10) is panel (99 - 10, 20)
        assert_eq!(port(TouchMount { swap_xy: true, mirror_x: true, ..Default::default() }).panel_point(20, 10), (89, 20));
    }

    #[test]
    fn the_page_sets_environment_light_and_field() {
        let family: &'static Family = Box::leak(Box::new(Family::parse(TOML).unwrap()));
        let (env, light, mag) = (shared(Shtc3::new(shtc3::Variant::Shtc3)), shared(Ltr553::new(ltr553::Variant::Ltr553)), shared(Bmm150::new()));
        let mut b = Board::new(&family.devices[0], AlwaysOn).with_env(&env).with_light(&light).with_mag(&mag).ready();
        let mut cmd = |text: &str| b.host_command(&parse_json(text).unwrap()).unwrap();
        cmd(r#"{"t":"env","temperature":31.5,"humidity":70}"#);
        cmd(r#"{"t":"light","lux":1200,"proximity":0.5}"#);
        cmd(r#"{"t":"mag","field":[1,2,3]}"#);
        let e = env.lock().unwrap().env;
        assert_eq!((e.temperature, e.humidity), (31.5, 70.0));
        let l = light.lock().unwrap().light;
        assert_eq!((l.lux, l.proximity), (1200.0, 0.5));
        assert_eq!(mag.lock().unwrap().field_ut, [1.0, 2.0, 3.0]);
        let state = b.host_state();
        assert!(state.contains("\"env\":{\"temperature\":31.50") && state.contains("\"lux\":1200.0") && state.contains("\"mag\":[1.00,2.00,3.00]"), "{state}");
        assert!(parse_json(&format!("{{{state}}}")).is_ok());
    }
}
