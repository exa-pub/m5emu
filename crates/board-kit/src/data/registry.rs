//! The chips a device's data can name, by their directory in `crates/chips` (`axp192`,
//! `ft6336u`), and how each is made and what it is to the board: a chip on an I2C bus, the
//! power chip, a clock, a motion sensor, a touch panel, an IO expander, a camera, an audio part.
//! The board kit stays device-neutral: an entry is a chip model's constructor and the roles its
//! traits give it, never a board.
//!
//! A chip missing here is one line in `make`: its constructor, then `.i2c(&c)` and the roles.
use super::PartSpec;
use crate::{shared, I2cBus, Shared, SpiBus};
use chips::power::Out;
use chips::audio::{AudioChip, AudioIn, AudioOut, ChipIn, ChipOut, Src};
use chips::display::{Display, PanelSpec};
use chips::io_expander::IoExpander;
use chips::power::PowerChip;
use chips::{CameraSensor, EnvironmentSensor, LightSensor, MotionSensor, RealTimeClock, TouchPanel};
use esp_periph::i2c::I2cDevice;

type AudioMaker<T> = Box<dyn Fn() -> (Shared<T>, &'static str)>;
type OutMaker = Box<dyn Fn(Vec<Shared<dyn AudioChip + Send>>) -> (Shared<dyn AudioOut>, &'static str)>;

/// A chip made for a part, with handles on it for each role it plays.
#[derive(Default)]
pub struct Made {
    /// the model's type, as the audit's coverage names it
    pub type_name: &'static str,
    /// the chip's whole state, saved or loaded: what the board puts back when its supply goes
    pub state: Option<crate::ChipState>,
    /// the address of its handle (a chip on two I2S lines is found by it)
    pub ptr: usize,
    pub i2c: Option<Box<dyn Fn(I2cBus, u8) -> I2cBus>>,
    /// the same behind a supply switch: it answers only while the gate is on
    pub i2c_powered: Option<Box<dyn Fn(I2cBus, u8, &crate::PowerGate) -> I2cBus>>,
    pub power: Option<Shared<dyn PowerChip>>,
    pub rtc: Option<Shared<dyn RealTimeClock>>,
    pub imu: Option<Shared<dyn MotionSensor>>,
    pub env: Option<Shared<dyn EnvironmentSensor>>,
    pub light: Option<Shared<dyn LightSensor>>,
    pub mag: Option<Shared<dyn chips::motion::Magnetometer>>,
    pub touch: Option<Shared<dyn TouchPanel>>,
    pub expander: Option<Shared<dyn IoExpander + Send>>,
    /// a display reached through the chip itself (an I2C OLED)
    pub display: Option<Shared<dyn Display>>,
    pub camera: Option<Shared<dyn CameraSensor>>,
    /// a part that is an I2S input or output of its own (the ES7210, the AW88298)
    pub audio_in: Option<Shared<dyn AudioIn>>,
    pub audio_out: Option<Shared<dyn AudioOut>>,
    /// an audio chip's capture and playback sides (`ChipIn`, `ChipOut`), and the chip as the
    /// analog stage after another
    pub chip_in: Option<AudioMaker<dyn AudioIn>>,
    pub chip_out: Option<OutMaker>,
    pub analog: Option<Shared<dyn AudioChip + Send>>,
    /// an input that switches it on (an amplifier's CTRL)
    pub enable: Option<Box<dyn Fn(bool) + Send>>,
    /// a current monitor: (channel, bus mV, mA, shunt mΩ)
    pub monitor: Option<Box<dyn Fn(usize, f64, f64, f64) + Send>>,
    /// a part on a UART of the SoC (a cellular modem), on its USB pins, or a slave on an SPI bus
    /// (put on the bus with its select and its BUSY pin)
    pub uart: Option<Shared<dyn chips::radio::UartPart>>,
    pub usb: Option<Shared<dyn chips::radio::UsbPart>>,
    pub spi: Option<Box<dyn Fn(SpiBus, u8, Option<u8>) -> SpiBus>>,
    /// its interrupt output is pulled low (a clock's, a keyboard controller's), for `<part>.int`
    pub int: Option<Box<dyn Fn() -> bool + Send>>,
    /// outputs lines read as `<part>.<name>` (an LED driver's channels), and their names
    pub outs: Option<(Box<dyn Fn(&str) -> Option<Out> + Send>, &'static [&'static str])>,
    /// LEDs it drives itself, which a strip of the look shows
    pub leds: Option<Shared<dyn chips::led::LedArray + Send>>,
    /// the chip as a device on another chip's auxiliary I2C interface, and (on a chip that has
    /// one) that interface: attach a device at an address
    pub on_aux: Option<Box<dyn Fn() -> Box<dyn I2cDevice>>>,
    pub aux: Option<Box<dyn Fn(u8, Box<dyn I2cDevice>)>>,
    /// its own inputs by name, which a part's `chip_inputs` drive from lines
    pub inputs: Vec<(&'static str, Box<dyn Fn(bool) + Send>)>,
    /// a keyboard controller's key matrix: the key at (row, column) goes down or up
    pub keypad: Option<std::sync::Arc<dyn Fn(u8, u8, bool) + Send + Sync>>,
}

impl Made {
    fn of<T: emu_snap::Snap + 'static>(c: &Shared<T>) -> Made { let h = c.clone(); Made { state: Some(Box::new(move |s| h.lock().unwrap().snap(s))), type_name: std::any::type_name::<T>(), ptr: std::sync::Arc::as_ptr(c) as *const () as usize, ..Default::default() } }
    fn i2c<T: I2cDevice + 'static>(mut self, c: &Shared<T>) -> Self {
        let (a, b, g) = (c.clone(), c.clone(), c.clone());
        self.i2c = Some(Box::new(move |bus, addr| bus.chip(addr, &a)));
        self.i2c_powered = Some(Box::new(move |bus, addr, gate| bus.chip_powered(addr, &g, gate)));
        self.on_aux = Some(Box::new(move || Box::new(chips::OnBus { chip: b.clone(), pins: None })));
        self
    }
    fn power(mut self, c: Shared<dyn PowerChip>) -> Self { self.power = Some(c); self }
    fn rtc(mut self, c: Shared<dyn RealTimeClock>) -> Self { self.rtc = Some(c); self }
    fn imu(mut self, c: Shared<dyn MotionSensor>) -> Self { self.imu = Some(c); self }
    fn env(mut self, c: Shared<dyn EnvironmentSensor>) -> Self { self.env = Some(c); self }
    fn light(mut self, c: Shared<dyn LightSensor>) -> Self { self.light = Some(c); self }
    fn mag(mut self, c: Shared<dyn chips::motion::Magnetometer>) -> Self { self.mag = Some(c); self }
    fn touch(mut self, c: Shared<dyn TouchPanel>) -> Self { self.touch = Some(c); self }
    fn expander(mut self, c: Shared<dyn IoExpander + Send>) -> Self { self.expander = Some(c); self }
    fn display(mut self, c: Shared<dyn Display>) -> Self { self.display = Some(c); self }
    fn camera(mut self, c: Shared<dyn CameraSensor>) -> Self { self.camera = Some(c); self }
    fn audio_in(mut self, c: Shared<dyn AudioIn>) -> Self { self.audio_in = Some(c); self }
    fn audio_out(mut self, c: Shared<dyn AudioOut>) -> Self { self.audio_out = Some(c); self }
    fn spi<T: chips::SpiDevice + 'static>(mut self, c: &Shared<T>) -> Self { let c = c.clone(); self.spi = Some(Box::new(move |b, cs, busy| b.device(&c, cs, busy))); self }
    fn int(mut self, f: impl Fn() -> bool + Send + 'static) -> Self { self.int = Some(Box::new(f)); self }
    fn leds(mut self, c: Shared<dyn chips::led::LedArray + Send>) -> Self { self.leds = Some(c); self }
    /// An audio chip: its capture and playback sides, and itself as an analog stage.
    fn audio<T: AudioChip + Send + 'static>(mut self, c: &Shared<T>) -> Self {
        let (a, b) = (c.clone(), c.clone());
        self.chip_in = Some(Box::new(move || { let s: Shared<dyn AudioIn> = shared(ChipIn::new(a.clone())); (s, std::any::type_name::<ChipIn<T>>()) }));
        self.chip_out = Some(Box::new(move |after| {
            let out = after.into_iter().fold(ChipOut::new(b.clone()), |o, a| o.then_shared(a));
            let s: Shared<dyn AudioOut> = shared(out);
            (s, std::any::type_name::<ChipOut<T>>())
        }));
        self.analog = Some(c.clone());
        self
    }
}

/// The chips that are slaves on an SPI bus with a select (not display controllers).
pub const SPI_SLAVES: &[&str] = &["hx6538", "sx1262", "xpt2046", "xu316"];

/// The display controllers a part on an SPI, i80, RGB, DSI or HUB75 bus can be: their directories
/// in `crates/chips/src/display`, and `hub75` for plain shift drivers. The panel spec says what
/// such a part does; its `chip` says which controller the board carries.
pub const DISPLAYS: &[&str] = &[
    "axs15231b", "co5300", "ek79007", "fm6126a", "gc9107", "gc9309na", "gc9503", "gc9a01", "gc9d01n", "hi8561",
    "hub75", "hx8394", "ili9341", "ili9342c", "ili9486", "ili9881c", "it8951", "jd79653a", "jd9165", "jd9365",
    "jd9853", "nv3023", "nv3030b", "nv3041a", "rm67162", "rm69a10", "sh1106", "sh8601", "spd2010", "ssd1306",
    "ssd1677", "ssd1681", "ssd16xx", "ssd2677", "ssd2683", "st7102", "st7121", "st7123", "st7262", "st7305",
    "st7701s", "st7703", "st7735s", "st7789", "st77916", "st77922", "st7796",
];

/// The PDM microphones of `CHIPS`: their clock is the WS pin of their bus
/// (`crate::audio_clock`); `microphone` is one without a model of its own.
pub const PDM_MICROPHONES: &[&str] = &["microphone", "pdm_mic", "spm1423", "mp34dt05_a", "msm261d4030h1cpm", "msm261dhp006"];

/// The chips `make` knows, for the documentation and the tests.
pub const CHIPS: &[&str] = &[
    "aht20", "aw8737a", "aw87559", "aw88298", "aw9523b", "axp192", "axp2101", "axs15231b", "bm8563", "bmi270", "bmm150", "bq27220", "ch32v003",
    "ch32v006", "cst226se", "waveshare_dsi_mcu", "hx6538", "ml307", "nt26", "rndis_4g", "sx1262", "xpt2046", "xu316", "cst3530", "cst816", "cst820", "cst9217", "cst9220", "cw2017", "es7210", "es7243e", "es8156", "es8311", "es8374",
    "es8388", "es8389", "eta6098", "ft3168", "ft5x06", "ft6146", "ft6336u", "gc0308", "gc2145", "gt1151", "gt911", "hi8561", "i2s_amp", "i2s_mic",
    "icm_42607_p", "ics_43434", "ina226", "ina3221", "inmp441", "ip5306", "lp5562", "lsm6ds3tr_c", "ltr553", "ltr_303als", "m5ioe1", "m5pm1", "mcp4725",
    "max98357a", "microphone", "mp34dt05_a", "mpu6886", "msm261d4030h1cpm", "msm261dhp006", "msm261s4030h0r", "ns4150b", "ns4168", "ov02c10",
    "ov2640", "ov3660", "ov5640", "pca9557", "pcf85063a", "pcf8563", "pcm5100a", "pcm5101a", "pcm5102a", "pcm5122", "pdm_mic", "pi4ioe5v6408",
    "qma6100p", "qmi8658", "rx8130ce", "sc2336", "sc7a20", "sdcard", "sh1106", "sht30", "sht40", "shtc3", "si12t", "si5351", "spd2010", "sph0645lm4h_b",
    "spm1423", "ssd1306", "st7123", "st77922", "stm32g030", "stm8", "sy6970", "t_keyboard", "tas2780", "tca8418", "tca9554", "tca9555",
    "tlv320aic3204", "tpa6211a1", "tt21100", "xl9535", "xl9555", "xvf3800",
];

/// Whether `make` reads member `member` of a part of `chip` (beyond those every part may have).
pub fn takes(chip: &str, member: &str) -> bool {
    let chips: &[&str] = match member {
        "variant" => &["ltr553", "shtc3", "es8388", "tlv320aic3204", "i2s_amp", "i2s_mic", "pdm_mic", "ov5640", "aht20", "sy6970", "cst816", "cst9220", "gt911", "st7123"],
        "channel" => &["inmp441", "msm261s4030h0r", "max98357a", "i2s_amp", "i2s_mic", "ics_43434", "sph0645lm4h_b", "pdm_mic", "spm1423", "mp34dt05_a", "msm261d4030h1cpm", "msm261dhp006", "ns4168"],
        "cell_mah" => &["axp192", "bq27220", "cw2017"],
        "otp" => &["axp2101"],
        "key_points" => &["cst816"],
        "factory_size" => &["gt911", "gt1151"],
        "calibration" => &["xpt2046"],
        "version" => &["xu316"],
        "leds" => &["m5ioe1"],
        _ => &[],
    };
    chips.contains(&chip)
}

fn channel(p: &PartSpec) -> Result<bool, String> {
    match p.channel.as_deref() { None | Some("left") => Ok(false), Some("right") => Ok(true), Some(o) => Err(format!("channel {o:?}: left or right")) }
}

/// The variant `p` names, out of `known` (the first is the default).
fn variant<T: Copy>(p: &PartSpec, known: &[(&str, T)]) -> Result<T, String> {
    match p.variant.as_deref() {
        None => Ok(known[0].1),
        Some(v) => known.iter().find(|k| k.0 == v).map(|k| k.1)
            .ok_or_else(|| format!("variant {v:?}: one of {}", known.iter().map(|k| k.0).collect::<Vec<_>>().join(", "))),
    }
}

/// The chip of part `p`; `panel` is the panel spec the part resolved to, for a display;
/// `touch` the size of a touch panel (its `size`, else the look's).
pub fn make(p: &PartSpec, panel: Option<PanelSpec>, touch: Option<[u16; 2]>) -> Result<Made, String> {
    use chips::audio as au;
    use chips::touch as tp;
    let slot = || -> Result<Src, String> {
        match p.channel.as_deref() { Some("mix") => Ok(Src::Mix), _ => Ok(if channel(p)? { Src::Right } else { Src::Left }) }
    };
    let right = || channel(p);
    let size = || touch.ok_or("a touch panel needs its `size` (or the look's `touch`)");
    let cell = || p.cell_mah.map(|mah| chips::power::Cell::new(mah, 0.8)).ok_or("a fuel gauge needs `cell_mah`");
    let m = match p.chip.as_str() {
        "axp192" => {
            let mut a = chips::power::axp192::Axp192::new();
            // a cell of its own size, 80 % charged (as `cell`)
            if let Some(mah) = p.cell_mah { a.capacity_mah = mah; a.set_level(0.8); }
            let c = shared(a);
            Made::of(&c).i2c(&c).power(c.clone())
        }
        "axp2101" => {
            // the factory programming outlives every board built from this data: leaked once
            let otp: &'static [(u8, u8)] = if p.otp.is_empty() { &[] } else { Box::leak(p.otp.iter().map(|[r, v]| (*r, *v)).collect::<Vec<_>>().into_boxed_slice()) };
            let c = shared(chips::power::axp2101::Axp2101::with_otp(otp));
            Made::of(&c).i2c(&c).power(c.clone())
        }
        "ina3221" => {
            let c = shared(chips::power::ina3221::Ina3221::new());
            let h = c.clone();
            let mut m = Made::of(&c).i2c(&c);
            m.monitor = Some(Box::new(move |n, mv, ma, mohm| h.lock().unwrap().set_channel(n, mv, ma, mohm)));
            m
        }
        "bm8563" => { let c = shared(chips::rtc::bm8563::Bm8563::new()); Made::of(&c).i2c(&c).rtc(c.clone()) }
        "pcf85063a" => { let c = shared(chips::rtc::pcf85063a::Pcf85063a::new()); Made::of(&c).i2c(&c).rtc(c.clone()) }
        "bmi270" => {
            let c = shared(chips::motion::bmi270::Bmi270::new());
            let h = c.clone();
            let mut m = Made::of(&c).i2c(&c).imu(c.clone());
            m.aux = Some(Box::new(move |a, dev| h.lock().unwrap().attach_aux(a, dev)));
            m
        }
        "mpu6886" => { let c = shared(chips::motion::mpu6886::Mpu6886::new()); Made::of(&c).i2c(&c).imu(c.clone()) }
        "qmi8658" => { let c = shared(chips::motion::qmi8658::Qmi8658::new()); Made::of(&c).i2c(&c).imu(c.clone()) }
        "bmm150" => { let c = shared(chips::motion::bmm150::Bmm150::new()); Made::of(&c).i2c(&c).mag(c.clone()) }
        "ft6336u" => { let c = shared(chips::touch::ft6336u::Ft6336u::new()); Made::of(&c).i2c(&c).touch(c.clone()) }
        "ft5x06" => { let c = shared(chips::touch::ft5x06::new()); Made::of(&c).i2c(&c).touch(c.clone()) }
        "aw9523b" => { let c = shared(chips::io_expander::aw9523b::Aw9523b::new()); Made::of(&c).i2c(&c).expander(c.clone()) }
        "pca9557" => { let c = shared(chips::io_expander::pca9557::new()); Made::of(&c).i2c(&c).expander(c.clone()) }
        "tca9554" => { let c = shared(chips::io_expander::tca9554::Pca953x::new(chips::io_expander::tca9554::Variant::Tca9554)); Made::of(&c).i2c(&c).expander(c.clone()) }
        "tca9555" => { let c = shared(chips::io_expander::tca9555::new()); Made::of(&c).i2c(&c).expander(c.clone()) }
        "xl9555" => { let c = shared(chips::io_expander::xl9555::new()); Made::of(&c).i2c(&c).expander(c.clone()) }
        "pi4ioe5v6408" => { let c = shared(chips::io_expander::pi4ioe5v6408::Pi4ioe5v6408::new()); Made::of(&c).i2c(&c).expander(c.clone()) }
        "gc0308" => { let c = shared(chips::camera::gc0308::Gc0308::new()); Made::of(&c).i2c(&c).camera(c.clone()) }
        "ov2640" => { let c = shared(chips::camera::ov2640::Ov2640::new()); Made::of(&c).i2c(&c).camera(c.clone()) }
        "ov3660" => { let c = shared(chips::camera::ov3660::new()); Made::of(&c).i2c(&c).camera(c.clone()) }
        "ltr553" => {
            use chips::sensor::ltr553::Variant as V;
            let c = shared(chips::sensor::ltr553::Ltr553::new(variant(p, &[("ltr553", V::Ltr553), ("ltr303", V::Ltr303)])?));
            Made::of(&c).i2c(&c).light(c.clone())
        }
        "shtc3" => {
            use chips::sensor::shtc3::Variant as V;
            let c = shared(chips::sensor::shtc3::Shtc3::new(variant(p, &[("shtc3", V::Shtc3), ("gxhtc3", V::Gxhtc3)])?));
            Made::of(&c).i2c(&c).env(c.clone())
        }
        "es8311" => { let c = shared(au::es8311::Es8311::new()); Made::of(&c).i2c(&c).audio(&c) }
        "es7210" => { let c = shared(au::es7210::Es7210::new()); Made::of(&c).i2c(&c).audio_in(c.clone()) }
        "aw88298" => { let c = shared(au::aw88298::Aw88298::new()); Made::of(&c).i2c(&c).audio_out(c.clone()) }
        "ns4150b" => {
            let c = shared(au::ns4150b::Ns4150b::new());
            let h = c.clone();
            let mut m = Made::of(&c).audio(&c);
            m.enable = Some(Box::new(move |on| h.lock().unwrap().set_ctrl(on)));
            m
        }
        "inmp441" => { let c = shared(au::inmp441::new(channel(p)?)); Made::of(&c).audio(&c) }
        "msm261s4030h0r" => { let c = shared(au::msm261s4030h0r::new(channel(p)?)); Made::of(&c).audio(&c) }
        "max98357a" => {
            // SD_MODE: low shuts it down
            let c = shared(au::max98357a::new(slot()?));
            let h = c.clone();
            let mut m = Made::of(&c).audio(&c);
            m.enable = Some(Box::new(move |on| h.lock().unwrap().set_enable(on)));
            m
        }
        // ------------------------------------------------ audio
        "aw8737a" => {
            let c = shared(au::aw8737a::new());
            let h = c.clone();
            let mut m = Made::of(&c).audio(&c);
            m.enable = Some(Box::new(move |on| h.lock().unwrap().set_ctrl(on)));
            m
        }
        "tpa6211a1" => {
            let c = shared(au::tpa6211a1::Tpa6211a1::new());
            let h = c.clone();
            let mut m = Made::of(&c).audio(&c);
            m.enable = Some(Box::new(move |on| h.lock().unwrap().set_shutdown_pin(on)));
            m
        }
        "aw87559" => {
            let c = shared(au::aw87559::Aw87559::new());
            let h = c.clone();
            let mut m = Made::of(&c).i2c(&c).audio(&c);
            // `on` while its registers have the amplifier enabled
            m.outs = Some((Box::new(move |n| (n == "on").then(|| Out::Level(Some(h.lock().unwrap().enabled())))), &["on"]));
            m
        }
        "es7243e" => { let c = shared(au::es7243e::Es7243e::new()); Made::of(&c).i2c(&c).audio(&c) }
        "es8156" => { let c = shared(au::es8156::Es8156::new()); Made::of(&c).i2c(&c).audio(&c) }
        "es8374" => { let c = shared(au::es8374::Es8374::new()); Made::of(&c).i2c(&c).audio(&c) }
        "es8388" => {
            use au::es8388::Output;
            let c = shared(au::es8388::Es8388::new(variant(p, &[("out1", Output::Out1), ("out2", Output::Out2)])?));
            Made::of(&c).i2c(&c).audio(&c)
        }
        "es8389" => { let c = shared(au::es8389::Es8389::new()); Made::of(&c).i2c(&c).audio(&c) }
        "pcm5122" => { let c = shared(au::pcm5122::Pcm5122::new()); Made::of(&c).i2c(&c).audio(&c) }
        "tlv320aic3204" => {
            use au::tlv320aic3204::Output;
            let c = shared(au::tlv320aic3204::Tlv320aic3204::new(variant(p, &[("headphone", Output::Headphone), ("line_out", Output::LineOut)])?));
            Made::of(&c).i2c(&c).audio(&c)
        }
        // the ADDR resistor's offset from 0x38 (SLOSE75B Table 8-2) is the address's
        "tas2780" => {
            let a = p.address.ok_or("no address")?;
            if !(0x38..=0x3f).contains(&a) { return Err(format!("address {a:#04x}: a TAS2780 is at 0x38..0x3f")); }
            let c = shared(au::tas2780::Tas2780::new(a - 0x38));
            Made::of(&c).i2c(&c).audio(&c)
        }
        "i2s_amp" => {
            use au::i2s_amp::Variant as V;
            let v = variant(p, &[("generic", V::Generic), ("max98357a", V::Max98357a), ("ns4168", V::Ns4168), ("pcm5100a", V::Pcm5100a), ("pcm5101a", V::Pcm5101a), ("pcm5102a", V::Pcm5102a)])?;
            let c = shared(au::i2s_amp::I2sAmp::new(v, slot()?));
            let h = c.clone();
            let mut m = Made::of(&c).audio(&c);
            m.enable = Some(Box::new(move |on| h.lock().unwrap().set_enable(on)));
            m
        }
        "pcm5100a" => { let c = shared(au::pcm5100a::new()); Made::of(&c).audio(&c) }
        "pcm5101a" => { let c = shared(au::pcm5101a::new()); Made::of(&c).audio(&c) }
        "pcm5102a" => { let c = shared(au::pcm5102a::new()); Made::of(&c).audio(&c) }
        "i2s_mic" => {
            use au::i2s_mic::Variant as V;
            let v = variant(p, &[("generic", V::Generic), ("inmp441", V::Inmp441), ("ics_43434", V::Ics43434), ("msm261s4030h0r", V::Msm261s4030h0r), ("sph0645lm4h_b", V::Sph0645lm4hB)])?;
            let c = shared(au::i2s_mic::I2sMic::new(v, right()?));
            Made::of(&c).audio(&c)
        }
        "ics_43434" => { let c = shared(au::ics_43434::new(right()?)); Made::of(&c).audio(&c) }
        "sph0645lm4h_b" => { let c = shared(au::sph0645lm4h_b::new(right()?)); Made::of(&c).audio(&c) }
        "pdm_mic" => {
            use au::pdm_mic::Variant as V;
            let v = variant(p, &[("generic", V::Generic), ("spm1423", V::Spm1423), ("mp34dt05_a", V::Mp34dt05A), ("msm261d4030h1cpm", V::Msm261d4030h1cpm), ("msm261dhp006", V::Msm261dhp006)])?;
            let c = shared(au::pdm_mic::PdmMic::new(v, right()?));
            Made::of(&c).audio(&c)
        }
        "spm1423" => { let c = shared(au::spm1423::new(right()?)); Made::of(&c).audio(&c) }
        "mp34dt05_a" => { let c = shared(au::mp34dt05_a::new(right()?)); Made::of(&c).audio(&c) }
        "msm261d4030h1cpm" => { let c = shared(au::msm261d4030h1cpm::new(right()?)); Made::of(&c).audio(&c) }
        "msm261dhp006" => { let c = shared(au::msm261dhp006::new(right()?)); Made::of(&c).audio(&c) }
        "xvf3800" => { let c = shared(chips::dsp::xvf3800::Xvf3800::new()); Made::of(&c).i2c(&c).audio(&c) }
        // ------------------------------------------------ cameras, clocks, LEDs, keyboards
        "gc2145" => { let c = shared(chips::camera::gc2145::Gc2145::new()); Made::of(&c).i2c(&c).camera(c.clone()) }
        "ov02c10" => { let c = shared(chips::camera::ov02c10::Ov02c10::new()); Made::of(&c).i2c(&c).camera(c.clone()) }
        "sc2336" => { let c = shared(chips::camera::sc2336::Sc2336::new()); Made::of(&c).i2c(&c).camera(c.clone()) }
        "ov5640" => {
            use chips::camera::ov5640::Variant as V;
            let c = shared(chips::camera::ov5640::Ov5640::new(variant(p, &[("ov5640", V::Ov5640), ("ov3660", V::Ov3660)])?));
            Made::of(&c).i2c(&c).camera(c.clone())
        }
        // Waveshare's backlight microcontroller on a DSI display board (its brightness is not followed)
        "waveshare_dsi_mcu" => { let c = shared(chips::display::waveshare_dsi_mcu::WaveshareDsiMcu::new()); Made::of(&c).i2c(&c) }
        "mcp4725" => {
            let c = shared(chips::analog::mcp4725::Mcp4725::new());
            let h = c.clone();
            let mut m = Made::of(&c).i2c(&c);
            m.outs = Some((Box::new(move |n| (n == "vout").then(|| Out::Mv(h.lock().unwrap().output_mv()))), &["vout"]));
            m
        }
        "si5351" => { let c = shared(chips::clock::si5351::Si5351::new()); Made::of(&c).i2c(&c) }
        "lp5562" => {
            use chips::led::lp5562::Channel;
            let c = shared(chips::led::lp5562::Lp5562::new());
            let h = c.clone();
            let mut m = Made::of(&c).i2c(&c);
            m.outs = Some((Box::new(move |n| {
                let ch = match n { "r" => Channel::R, "g" => Channel::G, "b" => Channel::B, "w" => Channel::W, _ => return None };
                Some(Out::Duty(h.lock().unwrap().duty(ch)))
            }), &["r", "g", "b", "w"]));
            m
        }
        // a touch-key controller: its channels are the columns of row 0
        "si12t" => {
            let c = shared(chips::touch::si12t::Si12t::new());
            let k = c.clone();
            let mut m = Made::of(&c).i2c(&c);
            m.keypad = Some(std::sync::Arc::new(move |_, col, down| k.lock().unwrap().set_channel(col as usize, down)));
            m
        }
        "tca8418" => {
            let c = shared(chips::io_expander::tca8418::Tca8418::new());
            let (h, k) = (c.clone(), c.clone());
            let mut m = Made::of(&c).i2c(&c).int(move || h.lock().unwrap().int_low());
            m.keypad = Some(std::sync::Arc::new(move |row, col, down| k.lock().unwrap().key(row, col, down)));
            m
        }
        // LILYGO's keyboard firmware on an ESP32-C3: its matrix of 7 rows by 5 columns, and its
        // backlight's duty as `light`
        "t_keyboard" => {
            let c = shared(chips::io_expander::t_keyboard::TKeyboard::new());
            let (h, k) = (c.clone(), c.clone());
            let mut m = Made::of(&c).i2c(&c);
            m.keypad = Some(std::sync::Arc::new(move |row, col, down| k.lock().unwrap().key(col as usize, row as usize, down)));
            m.outs = Some((Box::new(move |n| (n == "light").then(|| Out::Duty(h.lock().unwrap().light()))), &["light"]));
            m
        }
        "stm8" => { let c = shared(chips::io_expander::stm8::Stm8::new()); Made::of(&c).i2c(&c) }
        // ------------------------------------------------ IO expanders
        "ch32v003" => { let c = shared(chips::io_expander::ch32v003::Ch32v003::new()); Made::of(&c).i2c(&c).expander(c.clone()) }
        "ch32v006" => { let c = shared(chips::io_expander::ch32v006::new()); Made::of(&c).i2c(&c).expander(c.clone()) }
        "m5ioe1" => {
            let c = shared(match p.leds { Some(n) => chips::io_expander::m5ioe1::M5ioe1::with_leds(n), None => chips::io_expander::m5ioe1::M5ioe1::new() });
            let h = c.clone();
            let mut m = Made::of(&c).i2c(&c).expander(c.clone()).leds(c.clone());
            // its PWM channels CH1..CH4, valued by their duty (0 while one is off)
            m.outs = Some((Box::new(move |n| {
                let ch = ["pwm1", "pwm2", "pwm3", "pwm4"].iter().position(|x| *x == n)?;
                Some(Out::Duty(h.lock().unwrap().pwm(ch).unwrap_or(0.0)))
            }), &["pwm1", "pwm2", "pwm3", "pwm4"]));
            m
        }
        "stm32g030" => { let c = shared(chips::io_expander::stm32g030::EchoPyramidCtrl::new()); Made::of(&c).i2c(&c).expander(c.clone()).leds(c.clone()) }
        "xl9535" => { let c = shared(chips::io_expander::xl9535::new()); Made::of(&c).i2c(&c).expander(c.clone()) }
        "m5pm1" => { let c = shared(chips::power::m5pm1::M5pm1::new()); Made::of(&c).i2c(&c).expander(c.clone()) }
        // ------------------------------------------------ motion, clocks, sensors
        "icm_42607_p" => { let c = shared(chips::motion::icm_42607_p::Icm42607::new()); Made::of(&c).i2c(&c).imu(c.clone()) }
        "lsm6ds3tr_c" => { let c = shared(chips::motion::lsm6ds3tr_c::Lsm6ds3trC::new()); Made::of(&c).i2c(&c).imu(c.clone()) }
        "qma6100p" => { let c = shared(chips::motion::qma6100p::Qma6100p::new()); Made::of(&c).i2c(&c).imu(c.clone()) }
        "sc7a20" => { let c = shared(chips::motion::sc7a20::new()); Made::of(&c).i2c(&c).imu(c.clone()) }
        "pcf8563" => { let c = shared(chips::rtc::pcf8563::Pcf8563::new()); Made::of(&c).i2c(&c).rtc(c.clone()) }
        "rx8130ce" => { let c = shared(chips::rtc::rx8130ce::Rx8130ce::new()); Made::of(&c).i2c(&c).rtc(c.clone()) }
        "aht20" => {
            use chips::sensor::aht20::Variant as V;
            let c = shared(chips::sensor::aht20::Aht20::new(variant(p, &[("aht20", V::Aht20), ("aht30", V::Aht30)])?));
            Made::of(&c).i2c(&c).env(c.clone())
        }
        "sht30" => { let c = shared(chips::sensor::sht30::Sht3x::new()); Made::of(&c).i2c(&c).env(c.clone()) }
        "sht40" => { let c = shared(chips::sensor::sht40::Sht4x::new()); Made::of(&c).i2c(&c).env(c.clone()) }
        "ltr_303als" => { let c = shared(chips::sensor::ltr_303als::new()); Made::of(&c).i2c(&c).light(c.clone()) }
        // ------------------------------------------------ power
        "bq27220" => { let c = shared(chips::power::bq27220::Bq27220::new(cell()?)); Made::of(&c).i2c(&c).power(c.clone()) }
        "cw2017" => { let c = shared(chips::power::cw2017::Cw2017::new(cell()?)); Made::of(&c).i2c(&c).power(c.clone()) }
        "eta6098" => { let c = shared(chips::power::eta6098::Eta6098::new()); Made::of(&c).power(c.clone()) }
        "ip5306" => { let c = shared(chips::power::ip5306::Ip5306::new()); Made::of(&c).i2c(&c).power(c.clone()) }
        "sy6970" => {
            use chips::power::sy6970::Variant as V;
            let c = shared(chips::power::sy6970::Sy6970::new(variant(p, &[("sy6970", V::Sy6970), ("bq25896", V::Bq25896)])?));
            Made::of(&c).i2c(&c).power(c.clone())
        }
        "ina226" => {
            let c = shared(chips::power::ina226::Ina226::new());
            let h = c.clone();
            let mut m = Made::of(&c).i2c(&c);
            m.monitor = Some(Box::new(move |_, mv, ma, mohm| h.lock().unwrap().set_channel(mv, ma, mohm)));
            m
        }
        // ------------------------------------------------ radios, DSPs on SPI
        "ml307" => { let c = shared(chips::radio::ml307::Ml307::new()); let mut m = Made::of(&c); m.uart = Some(c.clone()); m }
        "nt26" => { let c = shared(chips::radio::nt26::Nt26::new()); let mut m = Made::of(&c); m.uart = Some(c.clone()); m }
        "rndis_4g" => { let c = shared(chips::radio::rndis_4g::Rndis4g::new()); let mut m = Made::of(&c); m.usb = Some(c.clone()); m }
        "sx1262" => { let c = shared(chips::radio::sx1262::Sx1262::new()); Made::of(&c).spi(&c) }
        "hx6538" => {
            // its supply and reset (asserted: held in reset), and SYNC: high while it has data
            // for the host
            let c = shared(chips::dsp::hx6538::Hx6538::new());
            let (h, r, q) = (c.clone(), c.clone(), c.clone());
            let mut m = Made::of(&c).spi(&c);
            m.inputs = vec![("supply", Box::new(move |on| r.lock().unwrap().set_powered(on))), ("reset", Box::new(move |on| q.lock().unwrap().set_reset(on)))];
            m.outs = Some((Box::new(move |n| (n == "sync").then(|| Out::Level(Some(h.lock().unwrap().data_ready())))), &["sync"]));
            m
        }
        "xu316" => {
            use chips::dsp::xu316::Xu316;
            let c = shared(match p.version[..] {
                [a, b, c] => Xu316::new([a, b, c]),
                [a, b, c, d, e] => Xu316::with_spi_control([a, b, c, d, e]),
                _ => return Err("an XU316 needs its `version`: 3 bytes, or 5 with SPI control".into()),
            });
            let mut m = Made::of(&c).i2c(&c).audio(&c);
            let (r, q) = (c.clone(), c.clone());
            let (u, d) = (c.clone(), c.clone());
            // `up`, `down`: the buttons on its port A (asserted while pressed)
            m.inputs = vec![("reset", Box::new(move |on| AudioChip::set_reset(&mut *r.lock().unwrap(), on))), ("mic_mute", Box::new(move |on| q.lock().unwrap().set_mic_muted(on))),
                            ("up", Box::new(move |on| u.lock().unwrap().set_port_key(chips::dsp::xu316::PORT_A_UP, on))),
                            ("down", Box::new(move |on| d.lock().unwrap().set_port_key(chips::dsp::xu316::PORT_A_DOWN, on)))];
            if p.version.len() == 5 { m.spi(&c) } else { m }
        }
        // ------------------------------------------------ touch
        "xpt2046" => {
            use chips::touch::xpt2046::{Calibration, Xpt2046};
            let [w, h] = size()?;
            let cal = p.calibration.map_or_else(Calibration::default, |c| Calibration { x_min: c.x_min, x_max: c.x_max, y_min: c.y_min, y_max: c.y_max, swap_xy: c.swap_xy });
            let c = shared(Xpt2046::new(w, h).with_calibration(cal));
            Made::of(&c).spi(&c).touch(c.clone())
        }
        "cst816" => {
            use tp::cst816::Variant as V;
            let v = variant(p, &[("cst816s", V::Cst816s), ("cst816t", V::Cst816t), ("cst816d", V::Cst816d), ("cst820", V::Cst820), ("cst716", V::Cst716)])?;
            let points: Vec<(u16, u16)> = p.key_points.iter().map(|[x, y]| (*x, *y)).collect();
            let c = shared(tp::cst816::Cst816::new(v).with_key_points(&points));
            Made::of(&c).i2c(&c).touch(c.clone())
        }
        "cst820" => { let c = shared(tp::cst820::new()); Made::of(&c).i2c(&c).touch(c.clone()) }
        "cst9220" => {
            use tp::cst9220::Variant as V;
            let v = variant(p, &[("cst9220", V::Cst9220), ("cst9217", V::Cst9217), ("cst226se", V::Cst226se), ("cst328", V::Cst328)])?;
            let [w, h] = size()?;
            let c = shared(tp::cst9220::Hynitron::new(v, w, h));
            Made::of(&c).i2c(&c).touch(c.clone())
        }
        "cst9217" => { let [w, h] = size()?; let c = shared(tp::cst9217::new(w, h)); Made::of(&c).i2c(&c).touch(c.clone()) }
        "cst226se" => { let [w, h] = size()?; let c = shared(tp::cst226se::new(w, h)); Made::of(&c).i2c(&c).touch(c.clone()) }
        "cst3530" => { let [w, h] = size()?; let c = shared(tp::cst3530::Cst3530::new(w, h)); Made::of(&c).i2c(&c).touch(c.clone()) }
        "ft3168" => { let c = shared(tp::ft3168::new()); Made::of(&c).i2c(&c).touch(c.clone()) }
        "ft6146" => { let c = shared(tp::ft6146::new()); Made::of(&c).i2c(&c).touch(c.clone()) }
        "tt21100" => { let c = shared(tp::tt21100::Tt21100::new()); Made::of(&c).i2c(&c).touch(c.clone()) }
        "gt911" | "gt1151" => {
            use tp::gt911::{Gt911, Gt911At, Variant as V};
            let [w, h] = size()?;
            let mut g = Gt911::new(if p.chip == "gt911" { variant(p, &[("gt911", V::Gt911), ("gt1151", V::Gt1151)])? } else { V::Gt1151 }, w, h);
            if let Some([fw, fh]) = p.factory_size { g = g.with_factory_output(fw, fh); }
            if let Some(a) = p.latched { g.addr = a; }
            let c = shared(g);
            let mut m = Made::of(&c).touch(c.clone());
            let (chip, at) = (c.clone(), p.addresses.clone());
            // on one address, the chip itself; on several, one handle at each answering while
            // the chip has latched it
            m.i2c = Some(Box::new(move |b, a| if at.is_empty() { b.chip(a, &chip) } else { at.iter().fold(b, |b, &x| b.chip(x, &shared(Gt911At::new(&chip, x)))) }));
            m
        }
        "axs15231b" => { let c = shared(tp::axs15231b::Axs15231bTouch::new()); Made::of(&c).i2c(&c).touch(c.clone()) }
        "hi8561" => { let [w, h] = size()?; let c = shared(tp::hi8561::Hi8561Touch::new(w, h)); Made::of(&c).i2c(&c).touch(c.clone()) }
        "spd2010" => { let c = shared(tp::spd2010::Spd2010Touch::new()); Made::of(&c).i2c(&c).touch(c.clone()) }
        "st77922" => { let c = shared(tp::st77922::St77922Touch::new()); Made::of(&c).i2c(&c).touch(c.clone()) }
        "st7123" => {
            use tp::st7123::Variant as V;
            let [w, h] = size()?;
            let c = shared(tp::st7123::St7123::new(variant(p, &[("st7123", V::St7123), ("st7121", V::St7121)])?, w, h));
            Made::of(&c).i2c(&c).touch(c.clone())
        }
        "ns4168" => {
            // CTRL: below 0.4 V it shuts the amplifier down
            let c = shared(au::ns4168::new(slot()?));
            let h = c.clone();
            let mut m = Made::of(&c).audio(&c);
            m.enable = Some(Box::new(move |on| h.lock().unwrap().set_enable(on)));
            m
        }
        "ssd1306" | "sh1106" => {
            let spec = panel.ok_or("an OLED needs its panel (`panel`, or the device's `panels`)")?;
            let c = shared(chips::display::ssd1306::Oled::new(spec));
            Made::of(&c).i2c(&c).display(c.clone())
        }
        // `microphone` (board-kit's PDM microphone without a model of its own) and `sdcard`
        // are assembled by `build`; a display controller on SPI too
        other => return Err(format!("chip {other:?} is not in board_kit::data::registry")),
    };
    Ok(m)
}
