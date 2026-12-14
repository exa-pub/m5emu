//! What boards are assembled with. A device is not a type of its own here: it is a `Board`
//! put together from buses with chips on named pins (`I2cBus`, `SpiBus`), keys, LED strips, a
//! description of what it looks like (`DeviceInfo`), and one piece of code that is really its
//! own — its `Wiring`, which says how the power chip's outputs and the SoC's pins become the
//! supply, reset and backlight of the parts. Everything else (following the pins, answering
//! the buses, the host protocol, the state the web page shows) is shared.
//!
//! Adding a device: make a crate under `devices/`, build a `Board` in a function, describe it,
//! and list it in the emulator's registry. See `devices/README.md`.
pub mod i2c;
pub mod info;
pub mod softi2c;
pub mod spi;

pub use i2c::I2cBus;
pub use info::*;
pub use spi::{Alive, SpiBus, SpiSlave, NO_PIN};

use chips::display::{self as panel, Display};
use chips::power::PowerChip;
use chips::storage::sdcard::{self, SdCard};
use chips::led::sk6812::Strip;
use chips::{Motion, MotionSensor, RealTimeClock, TouchPanel};
use esp_periph::i2c::I2cDevice;
use esp_soc::board::{BoardEdge, BoardModel, SpiTransfer};
use esp_soc::json::Json;
use std::sync::{Arc, Mutex};

pub type Shared<T> = Arc<Mutex<T>>;
pub fn shared<T>(value: T) -> Shared<T> { Arc::new(Mutex::new(value)) }

/// CPU cycles per second of the clock board time is counted in.
pub const CYCLES_PER_SECOND: u64 = 240_000_000;
/// How often the parts that keep time are advanced.
const SLOW_PARTS_STEP_NS: u64 = 1_000_000;
fn ns(cycle: u64) -> u64 { (cycle as u128 * 1_000_000_000 / CYCLES_PER_SECOND as u128) as u64 }

/// The SoC's pins as the board sees them: which are driven as plain outputs and to what, and
/// which carry a PWM signal.
#[derive(Clone)]
pub struct Lines { pub out_enable: u64, pub out_level: u64, pub pwm: [Option<(f64, f64)>; 64] }
impl Default for Lines { fn default() -> Self { Lines { out_enable: 0, out_level: 0, pwm: [None; 64] } } }
impl Lines {
    /// The level the SoC drives `pin` to; `None` while it does not drive it.
    pub fn driven(&self, pin: u8) -> Option<bool> { (self.out_enable & (1u64 << pin) != 0).then_some(self.out_level & (1u64 << pin) != 0) }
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
#[derive(Clone, Debug, PartialEq)]
pub struct Rails {
    /// the board's supply is up (the SoC runs)
    pub powered: bool,
    pub panel_power: bool,
    pub panel_reset: bool,
    pub card_power: bool,
    pub touch_reset: bool,
    /// backlight luminance, 0..1
    pub backlight: f64,
    /// what else the board shows or does, by name, 0..1: `led`, `vibration`, `speaker`, ...
    pub outputs: Vec<(&'static str, f64)>,
}
impl Default for Rails {
    fn default() -> Self { Rails { powered: true, panel_power: true, panel_reset: false, card_power: true, touch_reset: false, backlight: 0.0, outputs: Vec::new() } }
}

/// The part of a device that is its own: how the outputs of its power chip and of the SoC's
/// pins reach the parts. A device holds handles on the chips it needs to ask.
pub trait Wiring {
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
    /// display fitted, for boards where it can be told by a pin.
    fn inputs(&self, _rails: &Rails, _panel: Option<&chips::display::PanelSpec>) -> Vec<(u8, bool)> { Vec::new() }
}
/// For a board with nothing switched: everything is on while the supply is.
pub struct AlwaysOn;
impl Wiring for AlwaysOn { fn rails(&self, _: &Lines) -> Rails { Rails { backlight: 1.0, ..Rails::default() } } }

pub struct TouchPort { pub chip: Shared<dyn TouchPanel>, pub int_pin: Option<u8>, pub width: u16, pub height: u16, int_level: bool }
/// A push key between a pin and ground.
pub struct Key { pub id: &'static str, pub pin: u8, pub down: bool }
pub struct StripPort { pub id: &'static str, pub pin: u8, pub strip: Strip }

pub struct Board {
    pub info: &'static DeviceInfo,
    pub i2c: Vec<I2cBus>,
    pub spi: Vec<SpiBus>,
    pub pmic: Option<Shared<dyn PowerChip>>,
    pub rtc: Option<Shared<dyn RealTimeClock>>,
    pub imu: Option<Shared<dyn MotionSensor>>,
    pub touch: Option<TouchPort>,
    /// a display that is not on an SPI bus of the board (an I2C OLED): the board shows it
    pub display_chip: Option<Shared<dyn Display>>,
    pub keys: Vec<Key>,
    pub strips: Vec<StripPort>,
    pub speaker_pin: Option<u8>,
    /// how many I2C controllers the SoC has: every chip answers each of them (set by the
    /// emulator from the SoC before the board is attached)
    pub i2c_controllers: u8,
    wiring: Box<dyn Wiring>,
    pub lines: Lines,
    pub rails: Rails,
    edges: Vec<BoardEdge>,
    released: Vec<u8>,
    extra_inputs: Vec<(u8, bool)>,
    cycle: u64,
    /// bumped when something the UI shows besides the pixels changed
    state_version: u64,
    gpio_events: u64,
    spi_transfers: u64,
    /// pins the wiring looks at
    watched: u64,
    /// board time (ns) the slow parts — power chip, clock, sensors — were last advanced to
    advanced_ns: u64,
}

fn flag(j: &Json, key: &str) -> Option<bool> {
    match j.get(key)? { Json::Bool(b) => Some(*b), Json::Int(i) => Some(*i != 0), Json::Str(s) => Some(s == "1" || s == "true"), _ => None }
}
fn vec3(j: &Json, key: &str) -> Option<[f32; 3]> {
    let a = j.get(key)?.as_arr()?;
    Some([a.first()?.as_f64()? as f32, a.get(1)?.as_f64()? as f32, a.get(2)?.as_f64()? as f32])
}

impl Board {
    pub fn new(info: &'static DeviceInfo, wiring: impl Wiring + 'static) -> Self {
        Board { info, i2c: Vec::new(), spi: Vec::new(), pmic: None, rtc: None, imu: None, touch: None, display_chip: None, keys: Vec::new(), strips: Vec::new(), speaker_pin: None, i2c_controllers: 2,
                wiring: Box::new(wiring), lines: Lines::default(), rails: Rails::default(), edges: Vec::new(), released: Vec::new(), extra_inputs: Vec::new(),
                cycle: 0, state_version: 0, gpio_events: 0, spi_transfers: 0, watched: u64::MAX, advanced_ns: 0 }
    }
    // ---------------------------------------------------------------- assembly
    pub fn with_i2c(mut self, bus: I2cBus) -> Self { self.i2c.push(bus); self }
    pub fn with_spi(mut self, bus: SpiBus) -> Self { self.spi.push(bus); self }
    pub fn with_pmic<T: PowerChip + 'static>(mut self, chip: &Shared<T>) -> Self { let c: Shared<dyn PowerChip> = chip.clone(); self.pmic = Some(c); self }
    pub fn with_rtc<T: RealTimeClock + 'static>(mut self, chip: &Shared<T>) -> Self { let c: Shared<dyn RealTimeClock> = chip.clone(); self.rtc = Some(c); self }
    pub fn with_imu<T: MotionSensor + 'static>(mut self, chip: &Shared<T>) -> Self { let c: Shared<dyn MotionSensor> = chip.clone(); self.imu = Some(c); self }
    /// A touch controller whose panel is `width` × `height` in its own coordinates.
    pub fn with_touch<T: TouchPanel + 'static>(mut self, chip: &Shared<T>, int_pin: Option<u8>, width: u16, height: u16) -> Self {
        let c: Shared<dyn TouchPanel> = chip.clone();
        self.touch = Some(TouchPort { chip: c, int_pin, width, height, int_level: true });
        self
    }
    /// A display reached some other way than through an SPI bus of the board (an OLED on I2C:
    /// put it on its bus too). It is the one the board shows.
    pub fn with_display<T: Display + 'static>(mut self, chip: &Shared<T>) -> Self { let c: Shared<dyn Display> = chip.clone(); self.display_chip = Some(c); self }
    pub fn with_key(mut self, id: &'static str, pin: u8) -> Self { self.keys.push(Key { id, pin, down: false }); self }
    pub fn with_strip(mut self, id: &'static str, pin: u8, leds: usize) -> Self { self.strips.push(StripPort { id, pin, strip: Strip::new(leds) }); self }
    pub fn with_speaker(mut self, pin: u8) -> Self { self.speaker_pin = Some(pin); self }
    /// Assembled: bring the parts in line with the wiring's power-on state.
    pub fn ready(mut self) -> Self { self.watched = self.wiring.watched_pins(); self.refresh(); self }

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
    fn card_slot(&mut self) -> Option<&mut Option<SdCard>> { self.spi.iter_mut().find_map(|b| b.card_slot()) }
    fn card(&self) -> Option<&Option<SdCard>> { self.spi.iter().find_map(|b| b.card_ref()) }
    fn alive(&self) -> Alive {
        Alive { panel: self.rails.powered && self.rails.panel_power && !self.rails.panel_reset, card: self.rails.powered && self.rails.card_power }
    }
    fn edge(&mut self, pin: u8, level: bool) { self.edges.push(BoardEdge { cycle: self.cycle, pin, level }); }

    /// Ask the wiring what the parts get now and apply what changed.
    fn refresh(&mut self) {
        let mut rails = self.wiring.rails(&self.lines);
        if let Some(p) = &self.pmic { rails.powered &= p.lock().unwrap().powered(); }
        if rails != self.rails {
            let old = std::mem::replace(&mut self.rails, rails.clone());
            self.state_version += 1;
            let panel_lost = (old.powered && !rails.powered) || (old.panel_power && !rails.panel_power) || (!old.panel_reset && rails.panel_reset);
            let card_lost = (old.powered && !rails.powered) || (old.card_power && !rails.card_power);
            if panel_lost { self.reset_displays(); }
            if card_lost { if let Some(Some(c)) = self.card_slot() { c.power_cycle(); } }
            if old.touch_reset != rails.touch_reset { if let Some(t) = &self.touch { t.chip.lock().unwrap().set_reset(rails.touch_reset); } }
        }
        let spec = self.with_shown(|p| *p.spec());
        let inputs = self.wiring.inputs(&self.rails, spec.as_ref());
        if inputs != self.extra_inputs {
            for &(pin, level) in &inputs { if !self.extra_inputs.contains(&(pin, level)) { self.edge(pin, level); } }
            self.extra_inputs = inputs;
        }
        self.update_touch_int();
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
        let Some(k) = self.keys.iter_mut().find(|k| k.id.eq_ignore_ascii_case(id)) else { return false };
        if k.down != down { k.down = down; let pin = k.pin; self.edge(pin, !down); self.state_version += 1; }
        true
    }
    fn pin_change(&mut self, pin: u8, level: bool) {
        let alive = self.alive();
        let mut edges = Vec::new();
        for bus in &mut self.spi { bus.pin_change(pin, level, alive, &mut edges); }
        for (pin, level) in edges { self.edge(pin, level); }
    }
}

impl BoardModel for Board {
    fn name(&self) -> &'static str { &self.info.id }

    fn gpio_changes(&mut self, changes: &[(u8, bool)]) {
        self.gpio_events += changes.len() as u64;
        for &(pin, level) in changes { self.pin_change(pin, level); }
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
    fn named_pin(&self, name: &str) -> Option<u8> { self.keys.iter().find(|k| k.id.eq_ignore_ascii_case(name)).map(|k| k.pin) }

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

    fn display(&self) -> Option<(u32, u32, Vec<u16>, u64)> {
        let alive = self.alive().panel;
        let (w, h, frame) = self.with_shown(|p| {
            let sp = p.spec();
            (sp.width as u32, sp.height as u32, if alive || p.keeps_picture() { p.frame() } else { vec![0; sp.width * sp.height] })
        })?;
        Some((w, h, frame, self.display_version()))
    }
    fn display_frames(&self) -> u64 { self.with_shown(|p| p.status().frames).unwrap_or(0) }
    fn display_version(&self) -> u64 { self.with_shown(|p| p.version()).unwrap_or(0).wrapping_add(self.state_version << 32) }
    fn display_quiet_push(&self) -> bool { true }
    fn gram(&self) -> Option<(Vec<u16>, usize, usize)> { self.with_shown(|p| p.gram()) }
    /// The SoC's RGB interface drives the panels that take their picture from it.
    fn lcd_frame(&mut self, w: u32, h: u32, rgb565: &[u8]) {
        if !self.alive().panel { return; }
        if let Some(p) = self.panel_mut() { p.rgb_frame(w, h, rgb565); }
        if let Some(d) = &self.display_chip { d.lock().unwrap().rgb_frame(w, h, rgb565); }
    }

    fn touch(&mut self, x: u16, y: u16, down: bool) {
        if let Some(t) = &self.touch { t.chip.lock().unwrap().touch(0, x.min(t.width - 1), y.min(t.height - 1), down); }
        // the interrupt may reach the SoC through another chip (an IO expander): the wiring says
        self.refresh();
    }

    fn input_levels(&self) -> Vec<(u8, bool)> {
        let mut v: Vec<(u8, bool)> = self.keys.iter().map(|k| (k.pin, !k.down)).collect();
        if let Some(TouchPort { int_pin: Some(pin), int_level, .. }) = &self.touch { v.push((*pin, *int_level)); }
        for bus in &self.spi { bus.input_levels(&mut v); }
        v.extend(self.extra_inputs.iter().copied());
        v
    }
    fn take_edges(&mut self) -> Vec<BoardEdge> { std::mem::take(&mut self.edges) }

    fn advance_to(&mut self, cycle: u64) {
        self.cycle = self.cycle.max(cycle);
        let now = ns(self.cycle);
        // batteries, clocks and sensors do not need more than a millisecond of resolution, and this
        // is called every time the SoC model catches its devices up
        // ... but what a chip drives after firmware talked to it (a rail, a reset line, an interrupt) follows at once
        let mut talked = false;
        for bus in &self.i2c { talked |= bus.take_touched(); }
        // displays with a refresh in progress (e-paper) drive BUSY as time passes
        let mut edges = Vec::new();
        for bus in &mut self.spi { bus.advance(now, &mut edges); }
        for (pin, level) in edges { self.edge(pin, level); }
        if let Some(d) = &self.display_chip { d.lock().unwrap().advance(now); }
        if now.saturating_sub(self.advanced_ns) < SLOW_PARTS_STEP_NS && self.advanced_ns != 0 { if talked { self.refresh(); } return; }
        self.advanced_ns = now.max(1);
        if let Some(p) = &self.pmic { let load = self.wiring.load_ma(&self.rails); p.lock().unwrap().advance(now, load); }
        self.refresh();
        if let Some(c) = &self.rtc { c.lock().unwrap().advance(now); }
        if let Some(c) = &self.imu { c.lock().unwrap().advance(now); }
        self.wiring.advance(now, &self.rails);
    }
    fn powered(&self) -> bool { self.pmic.as_ref().is_none_or(|p| p.lock().unwrap().powered()) }

    fn host_info(&self) -> String { self.info.to_json() }

    fn host_command(&mut self, cmd: &Json) -> Result<(), String> {
        let kind = cmd.get("t").and_then(Json::as_str).unwrap_or_default().to_string();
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
            "touch" => {
                let t = self.touch.as_ref().ok_or_else(|| no("touch panel"))?;
                let id = cmd.i64_or("id", 0).clamp(0, 1) as usize;
                let (x, y) = (cmd.i64_or("x", 0).clamp(0, t.width as i64 - 1) as u16, cmd.i64_or("y", 0).clamp(0, t.height as i64 - 1) as u16);
                t.chip.lock().unwrap().touch(id, x, y, flag(cmd, "down").unwrap_or(false));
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
                *self.card_slot().ok_or_else(|| no("card slot"))? = card;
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
            other => return Err(format!("unknown board command {other:?}")),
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
                *self.card_slot().ok_or_else(|| format!("{id} has no card slot"))? = Some(SdCard::new(sdcard::Backing::Memory(data)));
                self.state_version += 1;
                Ok(())
            }
            other => Err(format!("this board takes no {other}")),
        }
    }
    fn host_blob_get(&mut self, kind: &str) -> Option<Vec<u8>> {
        match (kind, self.card()) {
            ("sd", Some(Some(SdCard { backing: sdcard::Backing::Memory(image), .. }))) => Some(image.clone()),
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
            let touches: Vec<String> = t.chip.lock().unwrap().touches().iter().map(|(id, x, y)| format!("{{\"id\":{id},\"x\":{x},\"y\":{y}}}")).collect();
            s += &format!(",\"touch\":[{}]", touches.join(","));
        }
        if !self.keys.is_empty() {
            let keys: Vec<String> = self.keys.iter().map(|k| format!("\"{}\":{}", k.id, k.down)).collect();
            s += &format!(",\"keys\":{{{}}}", keys.join(","));
        }
        match self.card() {
            Some(Some(c)) => s += &format!(",\"sd\":{{\"present\":true,\"bytes\":{},\"reads\":{},\"writes\":{}}}", c.size_bytes(), c.blocks_read, c.blocks_written),
            Some(None) => s += ",\"sd\":{\"present\":false}",
            None => {}
        }
        if let Some(c) = &self.rtc { s += &format!(",\"rtc\":{}", c.lock().unwrap().unix()); }
        if let Some(c) = &self.imu {
            let m: Motion = c.lock().unwrap().motion();
            s += &format!(",\"imu\":{{\"accel\":[{:.3},{:.3},{:.3}],\"gyro\":[{:.2},{:.2},{:.2}]}}", m.accel_g[0], m.accel_g[1], m.accel_g[2], m.gyro_dps[0], m.gyro_dps[1], m.gyro_dps[2]);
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
        if let Some(Some(c)) = self.card() { s += &format!("\n[emu] sd: {} commands, {} blocks read, {} written", c.commands, c.blocks_read, c.blocks_written); }
        for sp in &self.strips { s += &format!("\n[emu] leds {}: {} refreshes", sp.id, sp.strip.frames); }
        s
    }
}
