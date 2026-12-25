//! Boards built from data: the `wiring` table of a device's `device.toml` says which chips sit
//! on which buses and pins and how the outputs of power chips, IO expanders and SoC pins become
//! the supply, reset, backlight and other lines of the parts. `build` assembles a `Board` from
//! it with the chips of `registry` and a generic `Wiring` (`wiring::DataWiring`); a family whose
//! devices are all data needs no Rust beyond one line in its vendor's `lib.rs`
//! (`board_kit::data_family!`). The schema is described in this crate's README.
//!
//! What the data cannot say goes into a hook: a part written in Rust in the family's crate,
//! registered by name (`Hook`), whose outputs lines read like a chip's.
pub mod build;
pub mod check;
pub mod registry;
pub mod wiring;

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub use build::build;

/// A level: `high` or `low`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Level { #[serde(alias = "up")] High, #[serde(alias = "down")] Low }
impl Level { pub fn high(self) -> bool { self == Level::High } }

/// The `wiring` table of a device.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct WiringSpec {
    /// the buses: their kind and pins
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bus: Vec<BusSpec>,
    /// the chips and other parts, in the order they are put on their buses
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub part: Vec<PartSpec>,
    /// named lines that parts, outputs and inputs refer to
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub lines: BTreeMap<String, Line>,
    /// lines the page shows by their name (`led`, `vibration`, `speaker`), in this order
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub outputs: Vec<String>,
    /// levels the board puts on SoC pins (`gpioN`) or on IO expander inputs (`part.pN`)
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub input: Vec<InputSpec>,
    /// voltages chips of the board put on analog pads (a DAC's output)
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub analog: Vec<AnalogSpec>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub key: Vec<KeySpec>,
    /// resistor ladders of keys on an analog pad
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ladder: Vec<LadderSpec>,
    /// addressable LED strings on a pin
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub strip: Vec<StripSpec>,
    /// resistors that pull a pin up or down, besides the I2C buses' pull-ups
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pull: Vec<PullSpec>,
    /// SoC pins connected to each other: jumpers, a header's loop-back
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub wire: Vec<Vec<u8>>,
    /// a pad that reads the cell's voltage through a divider
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub battery: Option<BatterySpec>,
    /// what the board draws from the system rail, for the power chip's fuel model
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub load: Option<LoadSpec>,
    /// a buzzer or speaker driven straight from this SoC pin
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speaker: Option<u8>,
    /// lines of the board's buses that IO expander outputs drive, by the number the buses know
    /// them by (from 64 up): a bus pin or a select names that number
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub expander_line: Vec<ExpanderLineSpec>,
    /// a second chip with firmware of its own (a Wi-Fi co-processor on SDIO)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub coprocessor: Option<CoprocessorSpec>,
}

/// A co-processor: its SoC (`esp32c6`), its enable (a SoC pin, or a line something else drives),
/// the main chip's SD host slot its SDIO slave is on, its flash.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct CoprocessorSpec {
    pub soc: String,
    pub enable: Line,
    pub sdio_slot: u8,
    pub flash_mb: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub guess: Option<String>,
    /// the state of the world the model picks for this value (on USB, a charged cell), not a guess
    #[serde(default, skip_serializing_if = "Option::is_none")] pub assumed: Option<String>,
}

/// A bus line an IO expander's output drives (`Board::with_expander_lines`): `line`, its number
/// on the buses, follows `from` (`part.pN`; high while the pin is an input).
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ExpanderLineSpec {
    pub line: u8,
    pub from: String,
}

/// A control line between a UART part and a SoC pin, by the part's name for it; `by = "part"`
/// when the part drives it (an input of the SoC), else the SoC does.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct UartLineSpec {
    pub name: String,
    pub pin: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub by: Option<String>,
}

/// A resistive touch panel's calibration: the raw readings at the glass's edges.
#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct CalibrationSpec {
    pub x_min: u16, pub x_max: u16, pub y_min: u16, pub y_max: u16,
    #[serde(default)] pub swap_xy: bool,
}

/// A HUB75 matrix: panels of `panel` (width, height) at `places` on a glass of `glass`.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct MatrixSpec {
    pub name: String,
    pub panel: [usize; 2],
    #[serde(default = "origin")] pub places: Vec<[usize; 2]>,
    pub glass: [usize; 2],
}
fn origin() -> Vec<[usize; 2]> { vec![[0, 0]] }

/// A bus: `kind` is `i2c`, `spi`, `i2s`, `uart`, `sdmmc`, `i80` (an Intel 8080 parallel bus:
/// `wr`, `data` D0..D7), `rgb` or `dsi` (a display the SoC's LCD or DSI controller drives, no
/// pins the board follows), `hub75` (`data`: R1 G1 B1 R2 G2 B2, A..E, LAT, OE, CLK; 255 for a
/// line left open), `dvp` (a camera's parallel port: `xclk`, `pclk`, `vsync`, `href`, `data`
/// D0..D7 as esp32-camera numbers them, the sensor's eight upper bits), `csi` (a MIPI-CSI camera,
/// its lanes on dedicated pins: `xclk` where a SoC pin clocks the sensor); the pins its kind has.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct BusSpec {
    pub id: String,
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub sda: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub scl: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub sclk: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub mosi: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub miso: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub mclk: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub bclk: Option<u8>,
    /// word select (LRCK); a PDM microphone's clock
    #[serde(default, skip_serializing_if = "Option::is_none")] pub ws: Option<u8>,
    /// data from the SoC (to a codec's DAC or an amplifier)
    #[serde(default, skip_serializing_if = "Option::is_none")] pub dout: Option<u8>,
    /// data into the SoC (from an ADC or a microphone)
    #[serde(default, skip_serializing_if = "Option::is_none")] pub din: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub tx: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub rx: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub clk: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub cmd: Option<u8>,
    /// an i80 bus's write strobe
    #[serde(default, skip_serializing_if = "Option::is_none")] pub wr: Option<u8>,
    /// a DVP port's clock to the sensor, from the SoC (none where the sensor has an oscillator)
    #[serde(default, skip_serializing_if = "Option::is_none")] pub xclk: Option<u8>,
    /// a DVP port's pixel clock, frame sync and line valid (from the sensor)
    #[serde(default, skip_serializing_if = "Option::is_none")] pub pclk: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub vsync: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub href: Option<u8>,
    /// pins of the bus something besides the SoC drives (an IO expander's outputs as a 3-wire
    /// SPI), by name (`sclk`, `mosi`), in place of a SoC pin
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")] pub lines: BTreeMap<String, Line>,
    /// DAT0..DAT3 of an SD bus, D0..D7 of an i80 or DVP bus, the lines of a HUB75 connector
    #[serde(default, skip_serializing_if = "Vec::is_empty")] pub data: Vec<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub guess: Option<String>,
    /// the state of the world the model picks for this value (on USB, a charged cell), not a guess
    #[serde(default, skip_serializing_if = "Option::is_none")] pub assumed: Option<String>,
}

impl BusSpec {
    /// Its pin by the member's name.
    pub fn named(&self, name: &str) -> Option<u8> {
        match name {
            "sda" => self.sda, "scl" => self.scl, "sclk" => self.sclk, "mosi" => self.mosi, "miso" => self.miso, "mclk" => self.mclk, "bclk" => self.bclk, "ws" => self.ws,
            "dout" => self.dout, "din" => self.din, "tx" => self.tx, "rx" => self.rx, "clk" => self.clk, "cmd" => self.cmd, "wr" => self.wr, "xclk" => self.xclk,
            "pclk" => self.pclk, "vsync" => self.vsync, "href" => self.href, _ => None,
        }
    }
    /// The bus's pins by name, in a fixed order.
    pub fn pins(&self) -> Vec<(&'static str, u8)> {
        let named = [("sda", self.sda), ("scl", self.scl), ("sclk", self.sclk), ("mosi", self.mosi), ("miso", self.miso), ("mclk", self.mclk),
                     ("bclk", self.bclk), ("ws", self.ws), ("dout", self.dout), ("din", self.din), ("tx", self.tx), ("rx", self.rx), ("clk", self.clk), ("cmd", self.cmd),
                     ("wr", self.wr), ("xclk", self.xclk), ("pclk", self.pclk), ("vsync", self.vsync), ("href", self.href)];
        let mut v: Vec<(&'static str, u8)> = named.into_iter().filter_map(|(n, p)| p.map(|p| (n, p))).collect();
        let names: &[&'static str] = match self.kind.as_str() {
            "i80" | "dvp" => &["d0", "d1", "d2", "d3", "d4", "d5", "d6", "d7"],
            "hub75" => &["r1", "g1", "b1", "r2", "g2", "b2", "a", "b", "c", "d", "e", "lat", "oe", "clk"],
            _ => &["dat0", "dat1", "dat2", "dat3"],
        };
        for (i, &p) in self.data.iter().enumerate() { if p != u8::MAX { v.push((names[i.min(names.len() - 1)], p)); } }
        v
    }
}

/// A part: a chip of `registry` by its name (its directory in `crates/chips`), on `bus` at
/// `address` or selected by `cs`, with the lines it has.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct PartSpec {
    pub id: String,
    /// the model (`registry::CHIPS`); a display controller on an SPI bus takes its panel from
    /// `panel` or `glass`; empty for a part without a model (an I2S amplifier the SoC's
    /// output covers), listed for the wiring and built as nothing
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub chip: String,
    /// the part on the board where `chip` is a generic model of it (`spm1423` for `microphone`)
    #[serde(default, skip_serializing_if = "Option::is_none")] pub part: Option<String>,
    /// a part written in Rust in the family's crate (`Hook`), instead of `chip`
    #[serde(default, skip_serializing_if = "Option::is_none")] pub hook: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub bus: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub address: Option<u8>,
    /// chip select, active low: a SoC pin or a line (an IO expander's output)
    #[serde(default, skip_serializing_if = "Option::is_none")] pub cs: Option<Line>,
    /// a display's data/command pin
    #[serde(default, skip_serializing_if = "Option::is_none")] pub dc: Option<u8>,
    /// a display's BUSY output, on a SoC pin
    #[serde(default, skip_serializing_if = "Option::is_none")] pub busy: Option<u8>,
    /// a display's tearing-effect output, on a SoC pin
    #[serde(default, skip_serializing_if = "Option::is_none")] pub te: Option<u8>,
    /// the interrupt output (active low), on a SoC pin
    #[serde(default, skip_serializing_if = "Option::is_none")] pub int: Option<u8>,
    /// `false` for a chip that plays and records whose playback the board does not loop into
    /// its capture (no echo reference between its two sides)
    #[serde(default, skip_serializing_if = "Option::is_none")] pub loopback: Option<bool>,
    /// a chip's own inputs (`registry::make` names them: an XU316's `reset`, `mic_mute`), each
    /// following a line (asserted: the input is high)
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")] pub chip_inputs: BTreeMap<String, Line>,
    /// a touch panel's INT where a line, not a SoC pin, drives it while the chip lets it go (an
    /// expander's output: what a GT911 latches its address from)
    #[serde(default, skip_serializing_if = "Option::is_none")] pub int_from: Option<Line>,
    /// reset: asserted holds the part in reset
    #[serde(default, skip_serializing_if = "Option::is_none")] pub reset: Option<Line>,
    /// supply: asserted while the part is supplied; a chip on I2C answers only then, and forgets
    /// its registers when it goes
    #[serde(default, skip_serializing_if = "Option::is_none")] pub supply: Option<Line>,
    /// an audio part's analog supply where that rail is not its digital one (an ES8311's AVDD):
    /// without it the part neither plays nor records, and still answers and keeps its registers
    #[serde(default, skip_serializing_if = "Option::is_none")] pub analog_supply: Option<Line>,
    /// an amplifier's enable (CTRL, SD_MODE)
    #[serde(default, skip_serializing_if = "Option::is_none")] pub enable: Option<Line>,
    /// a display's backlight: its value 0..1 is the luminance
    #[serde(default, skip_serializing_if = "Option::is_none")] pub backlight: Option<Line>,
    /// a camera's PWDN: asserted powers it down
    #[serde(default, skip_serializing_if = "Option::is_none")] pub pwdn: Option<Line>,
    /// a camera's parallel port: the `dvp` bus it drives (its id)
    #[serde(default, skip_serializing_if = "Option::is_none")] pub dvp: Option<String>,
    /// the I2S bus whose clocks the part takes (its id)
    #[serde(default, skip_serializing_if = "Option::is_none")] pub i2s: Option<String>,
    /// the SoC's I2S data input the part drives
    #[serde(default, skip_serializing_if = "Option::is_none")] pub din: Option<u8>,
    /// the SoC's I2S data output the part plays
    #[serde(default, skip_serializing_if = "Option::is_none")] pub dout: Option<u8>,
    /// an analog part on the output of another part (an amplifier after a codec): its id
    #[serde(default, skip_serializing_if = "Option::is_none")] pub after: Option<String>,
    /// an echo reference: the inputs of this part (1-based) wired to the output of part `echo_of`
    #[serde(default, skip_serializing_if = "Option::is_none")] pub echo_of: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")] pub echo_inputs: Vec<u8>,
    /// the resistors between that output and each of these inputs, in ohms, both legs of a
    /// differential pair together: in series, and across the input. Default: the divider most
    /// boards copy from Espressif's (`chips::audio::Line::DIVIDER`); a direct wire is `echo_series = 0`
    #[serde(default, skip_serializing_if = "Option::is_none")] pub echo_series: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub echo_shunt: Option<u32>,
    /// a display's panel spec by name (`chips::display::spec_named`); default: the first of the
    /// device's `panels`
    #[serde(default, skip_serializing_if = "Option::is_none")] pub panel: Option<String>,
    /// a glass of the board's own, cut from a known panel spec
    #[serde(default, skip_serializing_if = "Option::is_none")] pub glass: Option<GlassSpec>,
    /// a touch panel's size in its own coordinates; default: the look's `touch`
    #[serde(default, skip_serializing_if = "Option::is_none")] pub size: Option<[u16; 2]>,
    /// how a touch panel is mounted over the display
    #[serde(default, skip_serializing_if = "Option::is_none")] pub mount: Option<MountSpec>,
    /// the card in a socket at start, MB (0: empty)
    #[serde(default, skip_serializing_if = "Option::is_none")] pub megabytes: Option<u32>,
    /// a chip variant, where its model has several (`registry`)
    #[serde(default, skip_serializing_if = "Option::is_none")] pub variant: Option<String>,
    /// an I2S microphone's or amplifier's channel: `left` or `right` (an amplifier: `mix`)
    #[serde(default, skip_serializing_if = "Option::is_none")] pub channel: Option<String>,
    /// a chip that latches one of several I2C addresses at reset (a GT911): put on the bus at
    /// each, it answers at the one it latched; `latched` is that address at power-on where it is
    /// not the chip's default
    #[serde(default, skip_serializing_if = "Vec::is_empty")] pub addresses: Vec<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub latched: Option<u8>,
    /// a fuel gauge's cell, mAh (it starts 80 % full)
    #[serde(default, skip_serializing_if = "Option::is_none")] pub cell_mah: Option<f64>,
    /// a power chip's factory programming: (register, value) at power-on
    #[serde(default, skip_serializing_if = "Vec::is_empty")] pub otp: Vec<[u8; 2]>,
    /// a touch controller's key areas, as points it reports (`Cst816::with_key_points`)
    #[serde(default, skip_serializing_if = "Vec::is_empty")] pub key_points: Vec<[u16; 2]>,
    /// a touch controller whose factory configuration reports this resolution until firmware
    /// writes its own (`Gt911::with_factory_output`)
    #[serde(default, skip_serializing_if = "Option::is_none")] pub factory_size: Option<[u16; 2]>,
    /// the SPI bus of a chip on I2C that is also an SPI slave (an XU316 with SPI control), with
    /// `cs`
    #[serde(default, skip_serializing_if = "Option::is_none")] pub spi: Option<String>,
    /// a UART part's control lines
    #[serde(default, skip_serializing_if = "Vec::is_empty")] pub uart_lines: Vec<UartLineSpec>,
    /// a resistive touch panel's calibration
    #[serde(default, skip_serializing_if = "Option::is_none")] pub calibration: Option<CalibrationSpec>,
    /// a chip's firmware version where its model takes one (an XU316's: 3 bytes, or 5 with SPI
    /// control)
    #[serde(default, skip_serializing_if = "Vec::is_empty")] pub version: Vec<u8>,
    /// a chip that drives LEDs of its own: how many, and the look's strip (`id`) that shows them
    #[serde(default, skip_serializing_if = "Option::is_none")] pub leds: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub strip: Option<String>,
    /// a HUB75 matrix's panels
    #[serde(default, skip_serializing_if = "Option::is_none")] pub matrix: Option<MatrixSpec>,
    /// a chip on the auxiliary I2C interface of part `behind` (a magnetometer behind an IMU), at
    /// `address`, instead of on a bus of the SoC
    #[serde(default, skip_serializing_if = "Option::is_none")] pub behind: Option<String>,
    /// a display's glass is mounted this many quarter turns clockwise from its controller's scan
    #[serde(default, skip_serializing_if = "Option::is_none")] pub turns: Option<u8>,
    /// a current monitor's channels: what each measures (`pmic.battery`, `pmic.input`)
    #[serde(default, skip_serializing_if = "Vec::is_empty")] pub measures: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub shunt_mohm: Option<f64>,
    /// `false` for a chip with a power model that does not switch the board (a fuel gauge
    /// beside a charger without a model of its own): lines read it, the board's power is not its
    #[serde(default, skip_serializing_if = "Option::is_none")] pub power_chip: Option<bool>,
    /// why a value of this part is a guess (it goes under the README's Known discrepancies)
    #[serde(default, skip_serializing_if = "Option::is_none")] pub guess: Option<String>,
    /// the state of the world the model picks for this value (on USB, a charged cell), not a guess
    #[serde(default, skip_serializing_if = "Option::is_none")] pub assumed: Option<String>,
}

/// A glass: `base` (a panel spec's name) showing `width` × `height` of its RAM from (`x`, `y`),
/// named `name`, mounted as the flags say; `mem_width` and `mem_height` set the RAM the
/// controller is taken to scan, where the board's setting differs from the base's.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct GlassSpec {
    pub base: String,
    pub name: String,
    pub width: usize,
    pub height: usize,
    #[serde(default)] pub x: usize,
    #[serde(default)] pub y: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub mem_width: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub mem_height: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub swap_xy: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub rows_reversed: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub cols_reversed: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub upside_down: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub bgr_glass: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub ips: Option<bool>,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct MountSpec {
    #[serde(default)] pub swap_xy: bool,
    #[serde(default)] pub mirror_x: bool,
    #[serde(default)] pub mirror_y: bool,
}

/// A line: a SoC pin (a number), a source or a named line (a string), or a table.
///
/// Sources: `gpioN`; `high`, `low`; `<part>.<output>` (a power chip's rail or pin as its
/// `PowerChip::out` names it, an IO expander's `pN`, `int` of a touch panel or expander, `on` of
/// a power chip, an output of a hook); `key.<id>` (a key the wiring holds).
#[derive(Clone, Debug, Serialize)]
#[serde(untagged)]
pub enum Line {
    Pin(u8),
    Name(String),
    Spec(LineSpec),
}

/// By hand, not `untagged`: a mistake inside a table is then reported as that table's (which member
/// is unknown), not as "no variant matches".
impl<'de> Deserialize<'de> for Line {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> serde::de::Visitor<'de> for V {
            type Value = Line;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result { f.write_str("a line: a SoC pin (a number), a source or a named line (a string), or a table") }
            fn visit_u64<E: serde::de::Error>(self, v: u64) -> Result<Line, E> { u8::try_from(v).map(Line::Pin).map_err(|_| E::custom(format!("pin {v}"))) }
            fn visit_i64<E: serde::de::Error>(self, v: i64) -> Result<Line, E> { u8::try_from(v).map(Line::Pin).map_err(|_| E::custom(format!("pin {v}"))) }
            fn visit_str<E: serde::de::Error>(self, v: &str) -> Result<Line, E> { Ok(Line::Name(v.to_string())) }
            fn visit_map<A: serde::de::MapAccess<'de>>(self, m: A) -> Result<Line, A::Error> { LineSpec::deserialize(serde::de::value::MapAccessDeserializer::new(m)).map(Line::Spec) }
        }
        d.deserialize_any(V)
    }
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct LineSpec {
    /// the source, or a named line
    #[serde(default, skip_serializing_if = "Option::is_none")] pub from: Option<String>,
    /// the level that asserts it (default high); a rail is high while on
    #[serde(default, skip_serializing_if = "Option::is_none")] pub active: Option<Level>,
    /// the level while nothing drives it (a resistor, an open drain's pull-up)
    #[serde(default, skip_serializing_if = "Option::is_none")] pub pull: Option<Level>,
    /// a rail is on from this voltage (default: any)
    #[serde(default, skip_serializing_if = "Option::is_none")] pub min_mv: Option<u32>,
    /// the value of a rail, 0..1, by a named curve (`wiring::Curve`)
    #[serde(default, skip_serializing_if = "Option::is_none")] pub curve: Option<CurveSpec>,
    /// asserted while all of these are / any of these is
    #[serde(default, skip_serializing_if = "Vec::is_empty")] pub all: Vec<Line>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")] pub any: Vec<Line>,
    /// the line counts only while this one is asserted: its value is 0 otherwise (a dimmer
    /// behind an enable)
    #[serde(default, skip_serializing_if = "Option::is_none")] pub gate: Option<Box<Line>>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub guess: Option<String>,
    /// the state of the world the model picks for this value (on USB, a charged cell), not a guess
    #[serde(default, skip_serializing_if = "Option::is_none")] pub assumed: Option<String>,
}

/// A named curve and its numbers: `knee` (`from_mv`, `to_mv`, `floor`), `proportional`
/// (`full_mv`, `min`).
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct CurveSpec {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub from_mv: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub to_mv: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub floor: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub full_mv: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub min: Option<f64>,
}

/// A level the board drives: `to` a SoC pin (`gpioN`) or an expander's input (`part.pN`), high
/// while `from` is asserted, low while it is not, floating while it floats.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct InputSpec {
    pub to: String,
    pub from: Line,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub guess: Option<String>,
    /// the state of the world the model picks for this value (on USB, a charged cell), not a guess
    #[serde(default, skip_serializing_if = "Option::is_none")] pub assumed: Option<String>,
}

/// An analog pad `pin` at the voltage of `from`, a chip's analog output (`dac.vout`).
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct AnalogSpec {
    pub pin: u8,
    pub from: Line,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub guess: Option<String>,
}

/// A key of the look: between `pin` and ground (or `active = "high"`: the pin is driven high
/// while it is held), on an `expander`'s `input`, on a `ladder` at `volts`, a `touch_key` of
/// the touch controller, an `encoder` (`[clk, dt]`), one a `hook` takes, one of a `keypad`
/// chip's matrix, or a `latch` key.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct KeySpec {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub pin: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub active: Option<Level>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub expander: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub input: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub ladder: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub volts: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub touch_key: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub encoder: Option<[u8; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub hook: Option<String>,
    /// a key of the key matrix of the chip `keypad` (a part's id: a keyboard controller), at
    /// `cell`, its row and column as the chip counts them
    #[serde(default, skip_serializing_if = "Option::is_none")] pub keypad: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub cell: Option<[u8; 2]>,
    /// the key works the cell's power latch only: on USB power the SoC sees nothing of it
    #[serde(default, skip_serializing_if = "std::ops::Not::not")] pub latch: bool,
    /// a switch each press moves (a slide switch the page works as a key): the wiring holds its
    /// position, `key.<id>` reads it, high once moved; a `pin` takes that level
    #[serde(default, skip_serializing_if = "std::ops::Not::not")] pub toggle: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub guess: Option<String>,
    /// the state of the world the model picks for this value (on USB, a charged cell), not a guess
    #[serde(default, skip_serializing_if = "Option::is_none")] pub assumed: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct LadderSpec {
    pub pin: u8,
    /// the pad's voltage while no key is held
    pub idle_v: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub guess: Option<String>,
    /// the state of the world the model picks for this value (on USB, a charged cell), not a guess
    #[serde(default, skip_serializing_if = "Option::is_none")] pub assumed: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct StripSpec {
    pub id: String,
    pub pin: u8,
    pub leds: usize,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct PullSpec { pub pin: u8, pub level: Level }

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct BatterySpec {
    pub pin: u8,
    /// the pad's share of the cell's voltage
    pub ratio: f32,
}

/// `base_ma` plus each term: `ma` × the value of `of` (`backlight`, an output, a line or a
/// source), `ceil`ed when asked; with `on_ma`, the term is `on_ma + ma × value` while the value
/// is above 0, else 0.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct LoadSpec {
    pub base_ma: f64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub terms: Vec<LoadTerm>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub guess: Option<String>,
    /// the state of the world the model picks for this value (on USB, a charged cell), not a guess
    #[serde(default, skip_serializing_if = "Option::is_none")] pub assumed: Option<String>,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct LoadTerm {
    pub of: String,
    pub ma: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub on_ma: Option<f64>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")] pub ceil: bool,
}

/// A part written in Rust for what data cannot say (a flip-flop a key toggles). Lines read its
/// outputs as `<part id>.<name>`.
pub trait Hook: emu_snap::Snap + Send {
    /// Its output `name`.
    fn out(&self, name: &str) -> Option<chips::power::Out>;
    /// The names `out` answers to.
    fn outs(&self) -> &'static [&'static str];
    /// A key of the look it takes (`hook` in a key): true when it took it.
    fn key(&mut self, _id: &str, _down: bool) -> bool { false }
    /// Time passes (ns).
    fn advance(&mut self, _now: u64) {}
    /// The names of its inputs, which a part's `chip_inputs` drive from lines.
    fn ins(&self) -> &'static [&'static str] { &[] }
    /// Its input `name` is asserted or not; called whenever the board's lines are read (from
    /// `Wiring::rails`, which only reads: a hook keeps what it latches in cells).
    fn input(&self, _name: &str, _asserted: bool) {}
}
emu_snap::snap_dyn!(dyn Hook);

/// A hook by its name in the data, and how to make one.
pub type HookDef = (&'static str, fn() -> Box<dyn Hook>);

/// The devices of a family described as data, with the hooks its data names.
pub fn devices(family: &'static crate::Family, hooks: &'static [HookDef]) -> Vec<crate::Device> {
    family.devices.iter().map(|info| {
        assert!(info.wiring.is_some(), "{}: no [wiring] in device.toml", info.id);
        crate::Device { info, build: Box::new(move || build(info, hooks).unwrap_or_else(|e| panic!("{}: {e}", info.id))) }
    }).collect()
}

/// The devices of family directory `$dir` of the calling crate (`src/$dir/device.toml`), built
/// from data, with hooks when they are given.
#[macro_export]
macro_rules! data_family {
    ($dir:literal) => { $crate::data_family!($dir, &[]) };
    ($dir:literal, $hooks:expr) => {{
        static FAMILY: std::sync::OnceLock<$crate::Family> = std::sync::OnceLock::new();
        let family = FAMILY.get_or_init(|| $crate::Family::parse(&$crate::data::family_text(
                include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/", $dir, "/device.toml")), env!("CARGO_MANIFEST_DIR"), $dir))
            .unwrap_or_else(|e| panic!("{}/device.toml: {e}", $dir)));
        $crate::data::devices(family, $hooks)
    }};
}

/// The environment variable that names a `devices` tree to read `device.toml` files from at run
/// time instead of the copies compiled in: a family's data can then change without a rebuild.
pub const DEVICES_DIR: &str = "M5EMU_DEVICES_DIR";

/// The text of family `dir`'s `device.toml` in the vendor crate at `manifest`: `compiled`, or
/// the file at `$M5EMU_DEVICES_DIR/<vendor>/src/<dir>/device.toml` when that is set.
pub fn family_text(compiled: &'static str, manifest: &str, dir: &str) -> std::borrow::Cow<'static, str> {
    let Some(root) = std::env::var_os(DEVICES_DIR) else { return compiled.into() };
    let vendor = std::path::Path::new(manifest).file_name().unwrap_or_default();
    let path = std::path::Path::new(&root).join(vendor).join("src").join(dir).join("device.toml");
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display())).into()
}

/// With `$M5EMU_DEVICES_DIR` set: each device of `devices` still built by code whose
/// `device.toml` on disk there has a `wiring` is built from that data instead (without hooks),
/// so that a family's data can be checked against its code before the code goes. Without it,
/// `devices` as they are.
pub fn from_disk(devices: Vec<crate::Device>) -> Vec<crate::Device> {
    let Some(root) = std::env::var_os(DEVICES_DIR) else { return devices };
    let mut on_disk: BTreeMap<String, &'static crate::DeviceInfo> = BTreeMap::new();
    let vendors = std::fs::read_dir(&root).unwrap_or_else(|e| panic!("{DEVICES_DIR}: {e}"));
    let mut files: Vec<std::path::PathBuf> = vendors.flatten()
        .flat_map(|v| std::fs::read_dir(v.path().join("src")).into_iter().flatten().flatten())
        .map(|f| f.path().join("device.toml")).filter(|p| p.is_file()).collect();
    files.sort();
    for path in files {
        let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let family: &'static crate::Family = Box::leak(Box::new(crate::Family::parse(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display()))));
        for d in &family.devices { if d.wiring.is_some() { on_disk.insert(d.id.clone(), d); } }
    }
    devices.into_iter().map(|d| match on_disk.get(d.id()) {
        Some(&info) if d.info.wiring.is_none() => crate::Device { info, build: Box::new(move || build(info, &[]).unwrap_or_else(|e| panic!("{}: {e}", info.id))) },
        _ => d,
    }).collect()
}

/// What `m5emu --wiring` prints for a device: its id, title, SoC and panels, how far the panel is
/// turned in the case (`look.screen_rotation`: a screenshot and a script's touches are in the panel's
/// own axes), and its wiring as the data says it (after `common` was merged), or `null` for a device still built by code.
pub fn wiring_json(info: &crate::DeviceInfo) -> serde_json::Value {
    serde_json::json!({
        "id": info.id, "title": info.title, "chip": info.chip, "panels": info.panels,
        "touch": info.look.touch, "screen_rotation": info.look.screen_rotation, "wiring": info.wiring,
    })
}

#[cfg(test)]
mod tests;
