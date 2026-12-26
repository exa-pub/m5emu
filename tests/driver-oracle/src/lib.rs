//! The chip models behind a C interface: one handle per chip, its I2C or display lines, and the
//! world around it (what the host sets and reads) by name. The reference drivers of `cpp/` are
//! compiled natively and talk to the models through it (README.md). A name the chip does not
//! have aborts the run, so that a check never passes on a typo.
use chips::audio::{Air, AudioChip, AudioIn, Line};
use chips::display::Display;
use chips::io_expander::IoExpander;
use chips::motion::Magnetometer;
use chips::power::{Out, PowerChip};
use chips::{EnvironmentSensor, LightSensor, MotionSensor, OnBus, RealTimeClock, TouchPanel};
use esp_periph::i2c::I2cDevice;
use std::ffi::{c_char, CStr, CString};
use std::sync::{Arc, Mutex};

type Shared<T> = Arc<Mutex<T>>;

/// The host-facing side of a chip.
enum Host {
    Power(Shared<dyn PowerChip>),
    Rtc(Shared<dyn RealTimeClock>),
    /// and the magnetometer on its auxiliary bus
    Motion(Shared<dyn MotionSensor>, Option<Shared<dyn Magnetometer>>),
    Field(Shared<dyn Magnetometer>),
    Env(Shared<dyn EnvironmentSensor>),
    Light(Shared<dyn LightSensor>),
    Touch(Shared<dyn TouchPanel>),
    Io(Shared<dyn IoExpander>),
    Audio(Shared<dyn AudioChip>),
    /// its microphones, heard one frame of `slots` at a time
    Mic(Shared<chips::audio::es7210::Es7210>),
    Amp(Shared<chips::audio::aw88298::Aw88298>),
    Ina226(Shared<chips::power::ina226::Ina226>),
    Ina3221(Shared<chips::power::ina3221::Ina3221>),
}

pub struct Chip { bus: Box<dyn I2cDevice>, host: Host, load_ma: f64 }
pub struct Glass { panel: Box<dyn Display>, frame: Vec<u16> }

fn die(what: &str) -> ! { eprintln!("driver-oracle: {what}"); std::process::abort() }
/// # Safety
/// `s` is a NUL-terminated string.
unsafe fn text<'a>(s: *const c_char) -> &'a str { CStr::from_ptr(s).to_str().unwrap_or_else(|_| die("not UTF-8")) }

fn make(name: &str, w: u16, h: u16) -> Chip {
    macro_rules! chip { ($host:ident, $c:expr) => {{ let c = Arc::new(Mutex::new($c)); Chip { bus: Box::new(OnBus { chip: c.clone(), pins: None }), host: Host::$host(c), load_ma: 80.0 } }} }
    macro_rules! motion { ($c:expr) => {{ let c = Arc::new(Mutex::new($c)); Chip { bus: Box::new(OnBus { chip: c.clone(), pins: None }), host: Host::Motion(c, None), load_ma: 0.0 } }} }
    use chips::{audio, io_expander as io, motion, power, rtc, sensor, touch};
    match name {
        "axp192" => chip!(Power, power::axp192::Axp192::default()),
        "axp2101" => chip!(Power, power::axp2101::Axp2101::default()),
        "sy6970" => chip!(Power, power::sy6970::Sy6970::new(power::sy6970::Variant::Sy6970)),
        "bq25896" => chip!(Power, power::sy6970::Sy6970::new(power::sy6970::Variant::Bq25896)),
        "bq27220" => chip!(Power, power::bq27220::Bq27220::default()),
        "ip5306" => chip!(Power, power::ip5306::Ip5306::default()),
        "cw2017" => chip!(Power, power::cw2017::Cw2017::default()),
        "ina226" => chip!(Ina226, power::ina226::Ina226::default()),
        "ina3221" => chip!(Ina3221, power::ina3221::Ina3221::default()),
        "bm8563" => chip!(Rtc, rtc::bm8563::Bm8563::default()),
        "pcf85063a" => chip!(Rtc, rtc::pcf85063a::Pcf85063a::default()),
        "rx8130ce" => chip!(Rtc, rtc::rx8130ce::Rx8130ce::default()),
        "bmi270" => motion!(motion::bmi270::Bmi270::default()),
        // on the auxiliary bus of the BMI270, as M5Stack wires it
        "bmi270+bmm150" => {
            let aux = Arc::new(Mutex::new(motion::bmm150::Bmm150::default()));
            let mut imu = motion::bmi270::Bmi270::default();
            imu.attach_aux(0x10, Box::new(OnBus { chip: aux.clone(), pins: None }));
            let c = Arc::new(Mutex::new(imu));
            Chip { bus: Box::new(OnBus { chip: c.clone(), pins: None }), host: Host::Motion(c, Some(aux)), load_ma: 0.0 }
        }
        "icm_42607_p" => motion!(motion::icm_42607_p::Icm42607::default()),
        "lis2dh12" => motion!(motion::lis2dh12::Lis2dh12::new(motion::lis2dh12::Variant::Lis2dh12)),
        "sc7a20" => motion!(motion::lis2dh12::Lis2dh12::new(motion::lis2dh12::Variant::Sc7a20)),
        "lsm6ds3tr_c" => motion!(motion::lsm6ds3tr_c::Lsm6ds3trC::default()),
        "mpu6886" => motion!(motion::mpu6886::Mpu6886::default()),
        "qma6100p" => motion!(motion::qma6100p::Qma6100p::default()),
        "qmi8658" => motion!(motion::qmi8658::Qmi8658::default()),
        "bmm150" => chip!(Field, motion::bmm150::Bmm150::default()),
        "aht20" => chip!(Env, sensor::aht20::Aht20::default()),
        "bme280" => chip!(Env, sensor::bme280::Bme280::new(sensor::bme280::Variant::Bme280)),
        "sht30" => chip!(Env, sensor::sht30::Sht3x::default()),
        "sht40" => chip!(Env, sensor::sht40::Sht4x::default()),
        "shtc3" => chip!(Env, sensor::shtc3::Shtc3::default()),
        "ltr553" => chip!(Light, sensor::ltr553::Ltr553::new(sensor::ltr553::Variant::Ltr553)),
        "ltr_303als" => chip!(Light, sensor::ltr553::Ltr553::new(sensor::ltr553::Variant::Ltr303)),
        "gt911" => chip!(Touch, touch::gt911::Gt911::new(touch::gt911::Variant::Gt911, w, h)),
        "gt1151" => chip!(Touch, touch::gt1151::new(w, h)),
        "gt9895" => chip!(Touch, touch::gt9895::Gt9895::default()),
        "cst816s" => chip!(Touch, touch::cst816::Cst816::new(touch::cst816::Variant::Cst816s)),
        "cst816t" => chip!(Touch, touch::cst816::Cst816::new(touch::cst816::Variant::Cst816t)),
        "cst816d" => chip!(Touch, touch::cst816::Cst816::new(touch::cst816::Variant::Cst816d)),
        "cst820" => chip!(Touch, touch::cst820::new()),
        "cst226se" => chip!(Touch, touch::cst226se::new(w, h)),
        "cst9217" => chip!(Touch, touch::cst9217::new(w, h)),
        "cst9220" => chip!(Touch, touch::cst9220::Hynitron::new(touch::cst9220::Variant::Cst9220, w, h)),
        "cst328" => chip!(Touch, touch::cst9220::Hynitron::new(touch::cst9220::Variant::Cst328, w, h)),
        "cst3530" => chip!(Touch, touch::cst3530::Cst3530::new(w, h)),
        "ft6336u" => chip!(Touch, touch::ft6336u::Ft6336u::default()),
        "ft5x06" => chip!(Touch, touch::ft5x06::new()),
        "ft3168" => chip!(Touch, touch::ft3168::new()),
        "chsc5816" => chip!(Touch, touch::chsc5816::Chsc5816::default()),
        "tt21100" => chip!(Touch, touch::tt21100::Tt21100::default()),
        "hi8561" => chip!(Touch, touch::hi8561::Hi8561Touch::new(w, h)),
        "spd2010" => chip!(Touch, touch::spd2010::Spd2010Touch::default()),
        "axs15231b" => chip!(Touch, touch::axs15231b::Axs15231bTouch::default()),
        "st77922" => chip!(Touch, touch::st77922::St77922Touch::default()),
        "st7123" => chip!(Touch, touch::st7123::St7123::new(touch::st7123::Variant::St7123, w, h)),
        "aw9523b" => chip!(Io, io::aw9523b::Aw9523b::default()),
        "ch32v003" => chip!(Io, io::ch32v003::Ch32v003::default()),
        "m5ioe1" => chip!(Io, io::m5ioe1::M5ioe1::default()),
        "pi4ioe5v6408" => chip!(Io, io::pi4ioe5v6408::Pi4ioe5v6408::default()),
        "tca9554" => chip!(Io, io::tca9554::Pca953x::new(io::tca9554::Variant::Tca9554)),
        "tca9555" => chip!(Io, io::tca9555::new()),
        "pca9557" => chip!(Io, io::pca9557::new()),
        "xl9555" => chip!(Io, io::xl9555::new()),
        "m5pm1" => chip!(Io, power::m5pm1::M5pm1::default()),
        "es8311" => chip!(Audio, audio::es8311::Es8311::default()),
        "es8156" => chip!(Audio, audio::es8156::Es8156::default()),
        "es7243e" => chip!(Audio, audio::es7243e::Es7243e::default()),
        "es8374" => chip!(Audio, audio::es8374::Es8374::default()),
        "es8388" => chip!(Audio, audio::es8388::Es8388::new(audio::es8388::Output::Out1)),
        "es8389" => chip!(Audio, audio::es8389::Es8389::default()),
        "tas5805m" => chip!(Audio, audio::tas5805m::Tas5805m::default()),
        "es7210" => chip!(Mic, audio::es7210::Es7210::default()),
        "aw88298" => chip!(Amp, audio::aw88298::Aw88298::default()),
        _ => die(&format!("no chip {name}")),
    }
}

impl Chip {
    fn advance(&mut self, now: u64) {
        match &self.host {
            Host::Power(c) => c.lock().unwrap().advance(now, self.load_ma),
            Host::Rtc(c) => c.lock().unwrap().advance(now),
            Host::Motion(c, aux) => { c.lock().unwrap().advance(now); if let Some(m) = aux { m.lock().unwrap().advance(now); } }
            Host::Field(c) => c.lock().unwrap().advance(now),
            Host::Env(c) => c.lock().unwrap().advance(now),
            Host::Light(c) => c.lock().unwrap().advance(now),
            Host::Touch(c) => c.lock().unwrap().advance(now),
            _ => {}
        }
    }
    fn set(&mut self, key: &str, v: f64) {
        let on = v != 0.0;
        match (&self.host, key) {
            (Host::Power(_), "load_ma") => self.load_ma = v,
            (Host::Power(c), "usb") => c.lock().unwrap().set_usb(on),
            (Host::Power(c), "bus5v") => c.lock().unwrap().set_bus5v(on),
            (Host::Power(c), "key") => c.lock().unwrap().key(on),
            (Host::Power(c), "battery_present") => c.lock().unwrap().set_battery_present(on),
            (Host::Power(c), "level") => c.lock().unwrap().set_battery_level(v),
            (Host::Power(c), "temperature") => c.lock().unwrap().set_temperature(v),
            (Host::Rtc(c), "unix") => c.lock().unwrap().set_unix(v as i64),
            (Host::Motion(_, Some(c)) | Host::Field(c), "mx" | "my" | "mz") => {
                let mut c = c.lock().unwrap();
                let mut f = c.field();
                f[match key { "mx" => 0, "my" => 1, _ => 2 }] = v as f32;
                c.set_field(f);
            }
            (Host::Motion(c, _), _) => {
                let mut c = c.lock().unwrap();
                let mut m = c.motion();
                match key {
                    "ax" => m.accel_g[0] = v as f32, "ay" => m.accel_g[1] = v as f32, "az" => m.accel_g[2] = v as f32,
                    "gx" => m.gyro_dps[0] = v as f32, "gy" => m.gyro_dps[1] = v as f32, "gz" => m.gyro_dps[2] = v as f32,
                    "temperature" => m.temperature = v as f32,
                    _ => die(&format!("set {key}")),
                }
                c.set_motion(m);
            }
            (Host::Env(c), _) => {
                let mut c = c.lock().unwrap();
                let mut e = c.environment();
                match key { "temperature" => e.temperature = v as f32, "humidity" => e.humidity = v as f32, "pressure" => e.pressure = v as f32, _ => die(&format!("set {key}")) }
                c.set_environment(e);
            }
            (Host::Light(c), _) => {
                let mut c = c.lock().unwrap();
                let mut l = c.light();
                match key { "lux" => l.lux = v as f32, "infrared" => l.infrared = v as f32, "proximity" => l.proximity = v as f32, _ => die(&format!("set {key}")) }
                c.set_light(l);
            }
            (Host::Touch(c), "reset") => c.lock().unwrap().set_reset(on),
            (Host::Touch(c), "int") => c.lock().unwrap().int_driven(if v < 0.0 { None } else { Some(on) }),
            (Host::Io(c), k) if k.starts_with("in") => c.lock().unwrap().set_input(k[2..].parse().unwrap_or_else(|_| die(k)), on),
            // the current monitors: `mv` on the bus and the drop over the shunt, per channel
            (Host::Ina226(c), "mv") => c.lock().unwrap().bus_mv = v,
            (Host::Ina226(c), "shunt_uv") => c.lock().unwrap().shunt_uv = v,
            (Host::Ina3221(c), k) if k.starts_with("mv") => c.lock().unwrap().bus_mv[k[2..].parse::<usize>().unwrap()] = v,
            (Host::Ina3221(c), k) if k.starts_with("shunt_uv") => c.lock().unwrap().shunt_uv[k[8..].parse::<usize>().unwrap()] = v,
            _ => die(&format!("set {key}")),
        }
    }
    fn get(&mut self, key: &str) -> f64 {
        let b = |x: bool| x as u8 as f64;
        let out = |o: Option<Out>| match o {
            Some(Out::Mv(v)) => v as f64,
            Some(Out::Level(Some(l))) => b(l),
            Some(Out::Level(None)) => -1.0,
            Some(Out::LowShare(x)) | Some(Out::Duty(x)) => x,
            None => die(&format!("get {key}")),
        };
        match &self.host {
            Host::Power(c) => {
                let c = c.lock().unwrap();
                let s = c.status();
                match key {
                    "powered" => b(c.powered()), "battery_mv" => s.battery_mv, "level" => s.level, "charging" => b(s.charging),
                    "charge_ma" => s.charge_ma, "discharge_ma" => s.discharge_ma, "boost" => b(s.boost),
                    _ => out(c.out(key)),
                }
            }
            Host::Rtc(c) => match key { "unix" => c.lock().unwrap().unix() as f64, "int_low" => b(c.lock().unwrap().int_low()), _ => die(key) },
            Host::Touch(c) if key == "int_low" => b(c.lock().unwrap().int_low()),
            Host::Io(c) => {
                let c = c.lock().unwrap();
                if key == "int_low" { return b(c.int_low()); }
                if let Some(n) = key.strip_prefix("out").and_then(|n| n.parse().ok()) { return c.output(n).map_or(-1.0, b); }
                out(c.out(key))
            }
            Host::Audio(c) => {
                let c = c.lock().unwrap();
                let (path, field) = match key.split_once('.') { Some(("play", f)) => (c.playback(), f), Some(("rec", f)) => (c.capture(), f), _ => die(key) };
                match field {
                    "live" => b(path.live()), "on" => b(path.on), "muted" => b(path.muted), "db0" => path.gain_db[0] as f64, "db1" => path.gain_db[1] as f64,
                    "bits" => path.port.bits as f64, "master" => b(path.port.master),
                    _ => die(key),
                }
            }
            Host::Amp(c) => match key { "gain" => c.lock().unwrap().gain(), _ => die(key) },
            // the sample 1000 at every input gives in slot n, from the wired level that 30 dB of gain
            // undoes (a microphone's noise would blur it): `slot<n>of<slots>`; -1 off
            Host::Mic(c) => {
                let (n, of) = key.strip_prefix("slot").and_then(|k| k.split_once("of")).unwrap_or_else(|| die(key));
                let (n, of): (usize, u8) = (n.parse().unwrap(), of.parse().unwrap());
                let mut c = c.lock().unwrap();
                // 30 dB below the ES7210's full scale of 6 dBV, by a direct wire
                c.set_reference_inputs(0b1111, Line { dbv: 6.0 - 30.0, series: 0.0, shunt: f32::INFINITY });
                c.capture_with_reference(&mut Air::default(), 16_000, of, 1, &[1000]).map_or(-1.0, |s| s[n] as f64)
            }
            _ => die(key),
        }
    }
}

/// # Safety
/// The callers are the C++ programs beside this crate: strings are NUL-terminated, handles come
/// from `chip_new` / `panel_new` and live until the program ends, buffers hold what they say.
#[no_mangle]
pub unsafe extern "C" fn chip_new(name: *const c_char, w: u16, h: u16) -> *mut Chip { Box::into_raw(Box::new(make(text(name), w, h))) }
/// # Safety
/// See `chip_new`.
#[no_mangle]
pub unsafe extern "C" fn chip_free(c: *mut Chip) { drop(Box::from_raw(c)) }
/// # Safety
/// See `chip_new`.
#[no_mangle]
pub unsafe extern "C" fn chip_start(c: *mut Chip, read: bool) -> bool { (*c).bus.start(read) }
/// # Safety
/// See `chip_new`.
#[no_mangle]
pub unsafe extern "C" fn chip_write(c: *mut Chip, b: u8) -> bool { (*c).bus.write(b) }
/// # Safety
/// See `chip_new`.
#[no_mangle]
pub unsafe extern "C" fn chip_read(c: *mut Chip) -> u8 { (*c).bus.read() }
/// # Safety
/// See `chip_new`.
#[no_mangle]
pub unsafe extern "C" fn chip_stop(c: *mut Chip) { (*c).bus.stop() }
/// # Safety
/// See `chip_new`.
#[no_mangle]
pub unsafe extern "C" fn chip_advance(c: *mut Chip, now_ns: u64) { (*c).advance(now_ns) }
/// # Safety
/// See `chip_new`.
#[no_mangle]
pub unsafe extern "C" fn chip_set(c: *mut Chip, key: *const c_char, v: f64) { (*c).set(text(key), v) }
/// # Safety
/// See `chip_new`.
#[no_mangle]
pub unsafe extern "C" fn chip_get(c: *mut Chip, key: *const c_char) -> f64 { (*c).get(text(key)) }
/// # Safety
/// See `chip_new`.
#[no_mangle]
pub unsafe extern "C" fn chip_touch(c: *mut Chip, id: usize, x: u16, y: u16, down: bool) {
    match &(*c).host { Host::Touch(t) => t.lock().unwrap().touch(id, x, y, down), _ => die("touch") }
}

/// The display `name` of `chips::display::specs`, on the bus it is specified with.
/// # Safety
/// See `chip_new`.
#[no_mangle]
pub unsafe extern "C" fn panel_new(name: *const c_char) -> *mut Glass {
    let spec = chips::display::spec_named(text(name)).unwrap_or_else(|| die(&format!("no panel {}", text(name))));
    Box::into_raw(Box::new(Glass { panel: chips::display::build(spec), frame: Vec::new() }))
}
/// # Safety
/// See `chip_new`.
#[no_mangle]
pub unsafe extern "C" fn panel_dc(p: *mut Glass, level: bool) { (*p).panel.set_dc(level) }
/// # Safety
/// See `chip_new`.
#[no_mangle]
pub unsafe extern "C" fn panel_deselect(p: *mut Glass) { (*p).panel.deselect() }
/// # Safety
/// See `chip_new`.
#[no_mangle]
pub unsafe extern "C" fn panel_write(p: *mut Glass, data: *const u8, bits: usize) { (*p).panel.write_bits(std::slice::from_raw_parts(data, bits.div_ceil(8)), bits) }
/// # Safety
/// See `chip_new`.
#[no_mangle]
pub unsafe extern "C" fn panel_read(p: *mut Glass, out: *mut u8, bits: usize) {
    let v = (*p).panel.read_bits(bits);
    std::ptr::copy_nonoverlapping(v.as_ptr(), out, v.len());
}
/// # Safety
/// See `chip_new`.
#[no_mangle]
pub unsafe extern "C" fn panel_rgb(p: *mut Glass, w: u32, h: u32, data: *const u8) { (*p).panel.rgb_frame(w, h, std::slice::from_raw_parts(data, (w * h * 2) as usize)) }
/// # Safety
/// See `chip_new`.
#[no_mangle]
pub unsafe extern "C" fn panel_reset(p: *mut Glass) { (*p).panel.reset() }
/// # Safety
/// See `chip_new`.
#[no_mangle]
pub unsafe extern "C" fn panel_advance(p: *mut Glass, now_ns: u64) { (*p).panel.advance(now_ns) }
/// The BUSY output's level, -1 when the controller has none.
/// # Safety
/// See `chip_new`.
#[no_mangle]
pub unsafe extern "C" fn panel_busy(p: *mut Glass) -> i32 { (*p).panel.busy().map_or(-1, |b| b as i32) }
/// The picture on the glass, RGB565, `w` × `h`; valid until the next call.
/// # Safety
/// See `chip_new`.
#[no_mangle]
pub unsafe extern "C" fn panel_frame(p: *mut Glass, w: *mut u32, h: *mut u32) -> *const u16 {
    let g = &mut *p;
    let (gw, gh) = g.panel.spec().shown();
    (*w, *h) = (gw as u32, gh as u32);
    g.frame = g.panel.frame();
    g.frame.as_ptr()
}
/// The run report's line: on, sleeping, inverted.
/// # Safety
/// See `chip_new`.
#[no_mangle]
pub unsafe extern "C" fn panel_report(p: *mut Glass) -> *mut c_char { CString::new((*p).panel.report()).unwrap().into_raw() }
