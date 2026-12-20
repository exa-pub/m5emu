//! The chips a device's data can name, by their directory in `crates/chips` (`axp192`,
//! `ft6336u`), and how each is made and what it is to the board: a chip on an I2C bus, the
//! power chip, a clock, a motion sensor, a touch panel, an IO expander, a camera, an audio part.
//! The board kit stays device-neutral: an entry is a chip model's constructor and the roles its
//! traits give it, never a board.
//!
//! A chip missing here is one line in `make`: its constructor, then `.i2c(&c)` and the roles.
use super::PartSpec;
use crate::{shared, I2cBus, Shared};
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
    /// the address of its handle (a chip on two I2S lines is found by it)
    pub ptr: usize,
    pub i2c: Option<Box<dyn Fn(I2cBus, u8) -> I2cBus>>,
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
}

impl Made {
    fn of<T: 'static>(c: &Shared<T>) -> Made { Made { type_name: std::any::type_name::<T>(), ptr: std::sync::Arc::as_ptr(c) as *const () as usize, ..Default::default() } }
    fn i2c<T: I2cDevice + 'static>(mut self, c: &Shared<T>) -> Self { let c = c.clone(); self.i2c = Some(Box::new(move |b, a| b.chip(a, &c))); self }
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

/// The chips `make` knows, for the documentation and the tests.
pub const CHIPS: &[&str] = &[
    "aw88298", "aw9523b", "axp192", "axp2101", "bm8563", "bmi270", "bmm150", "cst816", "es7210", "es8311", "es8388", "ft5x06", "ft6336u", "gc0308",
    "gc2145", "i2s_amp", "i2s_mic", "ina3221", "inmp441", "ltr553", "max98357a", "microphone", "mpu6886", "msm261s4030h0r", "ns4150b", "ns4168",
    "ov2640", "ov3660", "pca9557", "pcf85063a", "pcm5102a", "pdm_mic", "pi4ioe5v6408", "qmi8658", "sdcard", "sh1106", "shtc3", "ssd1306", "stm8",
    "tca9554", "tca9555", "xl9555",
];

fn channel(p: &PartSpec) -> Result<bool, String> {
    match p.channel.as_deref() { None | Some("left") => Ok(false), Some("right") => Ok(true), Some(o) => Err(format!("channel {o:?}: left or right")) }
}

/// The chip of part `p`; `panel` is the panel spec the part resolved to, for a display.
pub fn make(p: &PartSpec, panel: Option<PanelSpec>) -> Result<Made, String> {
    use chips::audio as au;
    let slot = || -> Result<Src, String> { Ok(if channel(p)? { Src::Right } else { Src::Left }) };
    let m = match p.chip.as_str() {
        "axp192" => { let c = shared(chips::power::axp192::Axp192::new()); Made::of(&c).i2c(&c).power(c.clone()) }
        "axp2101" => { let c = shared(chips::power::axp2101::Axp2101::new()); Made::of(&c).i2c(&c).power(c.clone()) }
        "ina3221" => {
            let c = shared(chips::power::ina3221::Ina3221::new());
            let h = c.clone();
            let mut m = Made::of(&c).i2c(&c);
            m.monitor = Some(Box::new(move |n, mv, ma, mohm| h.lock().unwrap().set_channel(n, mv, ma, mohm)));
            m
        }
        "bm8563" => { let c = shared(chips::rtc::bm8563::Bm8563::new()); Made::of(&c).i2c(&c).rtc(c.clone()) }
        "pcf85063a" => { let c = shared(chips::rtc::pcf85063a::Pcf85063a::new()); Made::of(&c).i2c(&c).rtc(c.clone()) }
        "bmi270" => { let c = shared(chips::motion::bmi270::Bmi270::new()); Made::of(&c).i2c(&c).imu(c.clone()) }
        "mpu6886" => { let c = shared(chips::motion::mpu6886::Mpu6886::new()); Made::of(&c).i2c(&c).imu(c.clone()) }
        "qmi8658" => { let c = shared(chips::motion::qmi8658::Qmi8658::new()); Made::of(&c).i2c(&c).imu(c.clone()) }
        "bmm150" => { let c = shared(chips::motion::bmm150::Bmm150::new()); Made::of(&c).i2c(&c).mag(c.clone()) }
        "ft6336u" => { let c = shared(chips::touch::ft6336u::Ft6336u::new()); Made::of(&c).i2c(&c).touch(c.clone()) }
        "cst816" => {
            use chips::touch::cst816::Variant as V;
            let v = match p.variant.as_deref() { None | Some("cst816s") => V::Cst816s, Some("cst816t") => V::Cst816t, Some("cst816d") => V::Cst816d,
                                                 Some("cst820") => V::Cst820, Some("cst716") => V::Cst716, Some(o) => return Err(format!("variant {o:?}: cst816s, cst816t, cst816d, cst820, cst716")) };
            let c = shared(chips::touch::cst816::Cst816::new(v)); Made::of(&c).i2c(&c).touch(c.clone())
        }
        "ft5x06" => { let c = shared(chips::touch::ft5x06::new()); Made::of(&c).i2c(&c).touch(c.clone()) }
        "aw9523b" => { let c = shared(chips::io_expander::aw9523b::Aw9523b::new()); Made::of(&c).i2c(&c).expander(c.clone()) }
        // an STM8 as the board's co-processor on I2C, a register file to the SoC
        "stm8" => { let c = shared(chips::io_expander::stm8::Stm8::new()); Made::of(&c).i2c(&c) }
        "pca9557" => { let c = shared(chips::io_expander::pca9557::new()); Made::of(&c).i2c(&c).expander(c.clone()) }
        "tca9554" => { let c = shared(chips::io_expander::tca9554::Pca953x::new(chips::io_expander::tca9554::Variant::Tca9554)); Made::of(&c).i2c(&c).expander(c.clone()) }
        "tca9555" => { let c = shared(chips::io_expander::tca9555::new()); Made::of(&c).i2c(&c).expander(c.clone()) }
        "xl9555" => { let c = shared(chips::io_expander::xl9555::new()); Made::of(&c).i2c(&c).expander(c.clone()) }
        "pi4ioe5v6408" => { let c = shared(chips::io_expander::pi4ioe5v6408::Pi4ioe5v6408::new()); Made::of(&c).i2c(&c).expander(c.clone()) }
        "gc0308" => { let c = shared(chips::camera::gc0308::Gc0308::new()); Made::of(&c).i2c(&c).camera(c.clone()) }
        "gc2145" => { let c = shared(chips::camera::gc2145::Gc2145::new()); Made::of(&c).i2c(&c).camera(c.clone()) }
        "ov2640" => { let c = shared(chips::camera::ov2640::Ov2640::new()); Made::of(&c).i2c(&c).camera(c.clone()) }
        "ov3660" => { let c = shared(chips::camera::ov3660::new()); Made::of(&c).i2c(&c).camera(c.clone()) }
        "ltr553" => { let c = shared(chips::sensor::ltr553::Ltr553::new(chips::sensor::ltr553::Variant::Ltr553)); Made::of(&c).i2c(&c).light(c.clone()) }
        "shtc3" => { let c = shared(chips::sensor::shtc3::Shtc3::new(chips::sensor::shtc3::Variant::Shtc3)); Made::of(&c).i2c(&c).env(c.clone()) }
        "es8311" => { let c = shared(au::es8311::Es8311::new()); Made::of(&c).i2c(&c).audio(&c) }
        "es8388" => {
            let out = match p.variant.as_deref() { None | Some("out1") => au::es8388::Output::Out1, Some("out2") => au::es8388::Output::Out2, Some(o) => return Err(format!("variant {o:?}: out1 or out2")) };
            let c = shared(au::es8388::Es8388::new(out)); Made::of(&c).i2c(&c).audio(&c)
        }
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
        "max98357a" => { let c = shared(au::max98357a::new(slot()?)); Made::of(&c).audio(&c) }
        "pcm5102a" => { let c = shared(au::pcm5102a::new()); Made::of(&c).audio(&c) }
        // a microphone or amplifier the board does not name
        "i2s_amp" => { let c = shared(au::i2s_amp::I2sAmp::new(au::i2s_amp::Variant::Generic, slot()?)); Made::of(&c).audio(&c) }
        "i2s_mic" => { let c = shared(au::i2s_mic::I2sMic::new(au::i2s_mic::Variant::Generic, channel(p)?)); Made::of(&c).audio(&c) }
        "pdm_mic" => { let c = shared(au::pdm_mic::PdmMic::new(au::pdm_mic::Variant::Generic, channel(p)?)); Made::of(&c).audio(&c) }
        "ns4168" => { let c = shared(au::ns4168::new(slot()?)); Made::of(&c).audio(&c) }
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
