use super::wiring::Curve;
use super::*;
use crate::{Family, Wiring};
use chips::power::Out;
use esp_soc::board::BoardModel;

/// The curves give, bit for bit, what the Core2's code computed before it was data.
#[test]
fn the_curves_are_the_formulas_they_replace() {
    let knee = Curve::Knee { from_mv: 2400.0, to_mv: 3300.0, floor: 0.08 };
    let motor = Curve::Proportional { full_mv: 3300.0, min: 0.3 };
    for mv in 0..4000u32 {
        let old = if mv < 2400 { 0.0 } else { (0.08 + 0.92 * (mv as f64 - 2400.0) / 900.0).clamp(0.0, 1.0) };
        assert_eq!(knee.at(mv).to_bits(), old.to_bits(), "{mv} mV");
        let old = if mv == 0 { 0.0 } else { (mv as f64 / 3300.0).clamp(0.3, 1.0) };
        assert_eq!(motor.at(mv).to_bits(), old.to_bits(), "{mv} mV");
    }
}

/// A flip-flop a key toggles: the kind of logic that is a hook.
#[derive(Default, emu_snap::Snap)]
struct FlipFlop { q: bool }
impl Hook for FlipFlop {
    fn out(&self, name: &str) -> Option<Out> { (name == "q").then_some(Out::Level(Some(self.q))) }
    fn outs(&self) -> &'static [&'static str] { &["q"] }
    fn key(&mut self, _: &str, down: bool) -> bool { if down { self.q = !self.q; } true }
}
static HOOKS: &[HookDef] = &[("flip_flop", || Box::new(FlipFlop::default()))];

const TOML: &str = r##"
[common]
chip = { soc = "esp32s3", package = "ESP32-S3", flash_mb = 8, psram_mb = 0 }
look = { width = 10.0, height = 10.0, corner = 1.0, color = "#000", screen = [0.0, 0.0, 0.0, 0.0], pixels = [0, 0] }

[common.wiring]
outputs = ["mute", "amp"]
bus = [{ id = "i2c", kind = "i2c", sda = 1, scl = 2 }]
part = [
  { id = "io", chip = "pca9557", bus = "i2c", address = 0x19 },
  { id = "rtc", chip = "bm8563", bus = "i2c", address = 0x51 },
  { id = "ff", hook = "flip_flop" },
]
key = [{ id = "mute", hook = "ff" }, { id = "talk", pin = 7, active = "high" }, { id = "boot", pin = 0 }]
input = [{ to = "gpio9", from = "ff.q" }, { to = "io.p3", from = "low" }]

[common.wiring.lines]
mute = "ff.q"
amp = { from = "io.p1", pull = "up" }

[[device]]
id = "a"
title = "A"
summary = "with the clock"

[[device]]
id = "b"
title = "B"
summary = "without the clock, with the amplifier inverted"
wiring.part = [{ id = "rtc", omit = true }]
wiring.lines = { amp = { from = "io.p1", active = "low" } }
"##;

#[test]
fn a_family_merges_by_id_and_builds_with_its_hook() {
    let family: &'static Family = Box::leak(Box::new(Family::parse(TOML).unwrap()));
    let (a, b) = (&family.devices[0], &family.devices[1]);
    assert_eq!(a.wiring.as_ref().unwrap().part.len(), 3);
    assert_eq!(b.wiring.as_ref().unwrap().part.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), ["io", "ff"], "omitted, order kept");
    assert!(matches!(&b.wiring.as_ref().unwrap().lines["amp"], Line::Spec(s) if s.pull.is_none()), "a line is replaced whole");
    assert!(build(a, &[]).err().unwrap().contains("no hook \"flip_flop\""));

    let mut board = build(a, HOOKS).unwrap();
    assert!(board.rtc.is_some());
    assert_eq!(board.rails.outputs, vec![("mute", 0.0), ("amp", 1.0)], "P1 is an input: pulled up");
    assert!(board.input_levels().contains(&(9, false)));
    board.host_command(&esp_soc::json::parse_json(r#"{"t":"key","name":"mute","down":true}"#).unwrap()).unwrap();
    assert_eq!(board.rails.outputs[0], ("mute", 1.0));
    assert!(board.input_levels().contains(&(9, true)), "the flip-flop's Q reaches GPIO9");
    assert!(!board.input_levels().iter().any(|l| l.0 == 7) && board.board_pulls().1 == 1 << 7, "an open key drives nothing: its pull-down holds the pin");
    assert_eq!(board.board_pulls().0, 1 << 0 | 1 << 1 | 1 << 2, "the key to ground and the I2C bus are pulled up");
    board.host_command(&esp_soc::json::parse_json(r#"{"t":"key","name":"talk","down":true}"#).unwrap()).unwrap();
    assert!(board.input_levels().contains(&(7, true)), "an active-high key drives its pin high while held");
    assert!(board.force_line("amp", Some(false)) && board.rails.outputs[1] == ("amp", 0.0));
    assert!(!board.force_line("nothing", Some(false)));
    let b = build(b, HOOKS).unwrap();
    assert!(b.rtc.is_none());
    assert_eq!(b.rails.outputs[1], ("amp", 0.0), "active low: P1 floats high");
}

#[test]
fn mistakes_in_the_data_are_named() {
    let bad = |wiring: &str| {
        let text = TOML.replacen("[[device]]\nid = \"a\"", &format!("[[device]]\nid = \"a\"\n{wiring}"), 1);
        let family: &'static Family = Box::leak(Box::new(Family::parse(&text).unwrap()));
        build(&family.devices[0], HOOKS).err().unwrap()
    };
    assert!(bad("wiring.lines = { amp = \"io.q1\" }").contains("no output \"q1\""), "{}", bad("wiring.lines = { amp = \"io.q1\" }"));
    assert!(bad("wiring.lines = { amp = \"nobody.p1\" }").contains("no part \"nobody\""));
    assert!(bad("wiring.part = [{ id = \"x\", chip = \"unobtainium\", bus = \"i2c\", address = 1 }]").contains("not in board_kit::data::registry"));
    let pmic = "wiring.part = [{ id = \"pmic\", chip = \"axp192\", bus = \"i2c\", address = 0x34 }]\nwiring.lines = { amp = \"pmic.ldo9\" }";
    assert!(bad(pmic).contains("it has: dcdc1"));
}

/// Data whose every member is well formed and that still describes no board.
#[test]
fn contradictions_in_the_data_are_refused() {
    let bad = |wiring: &str, says: &str| {
        let text = TOML.replacen("[[device]]\nid = \"a\"", &format!("[[device]]\nid = \"a\"\n{wiring}"), 1);
        let e = match Family::parse(&text) {
            Err(e) => e,
            Ok(f) => { let f: &'static Family = Box::leak(Box::new(f)); build(&f.devices[0], HOOKS).err().unwrap_or_else(|| panic!("taken: {wiring}")) }
        };
        assert!(e.contains(says), "{wiring}\n  says {e:?}\n  not {says:?}");
    };
    // lines that read themselves, directly, by way of others, and behind a gate
    bad(r#"wiring.lines = { amp = "amp" }"#, "line amp: it reads itself: amp -> amp");
    bad(r#"wiring.lines = { amp = { any = ["x", 5] }, x = { from = "y", active = "low" }, y = { from = "gpio3", gate = "amp" } }"#, "it reads itself: amp -> x -> y -> amp");
    bad(r#"wiring.lines = { spare = "gpio3" }"#, "line spare: nothing reads it");
    bad(r#"wiring.lines = { amp = { any = [5], all = [6] } }"#, "`all` or `any`");
    bad(r#"wiring.lines = { amp = { any = [5], pull = "up" } }"#, "`pull` needs `from`");
    bad(r#"wiring.lines = { amp = { from = "gpio5", active = "hgih" } }"#, "hgih");
    bad(r#"wiring.lines = { amp = { from = "gpio5", actve = "low" } }"#, "actve");
    bad(r#"wiring.lines = { amp = "gpio49" }"#, "GPIO 0 to 48");
    bad(r#"wiring.lines = { amp = "io.p8" }"#, "io has pins p0 to p7");
    bad(r#"wiring.key = [{ id = "boot", omit = true }, { id = "k", expander = "io", input = 8 }]"#, "no such pin of io");
    bad(r#"wiring.input = [{ to = "io.p8", from = "low" }]"#, "no such pin");
    // two things where one is meant
    bad(r#"wiring.bus = [{ id = "i2", kind = "i2c", sda = 3, scl = 4 }, { id = "i2", kind = "i2c", sda = 3, scl = 4 }]"#, "twice");
    bad(r#"wiring.part = [{ id = "io2", chip = "pca9557", bus = "i2c", address = 0x19 }]"#, "parts io and io2: both at address 0x19 on bus i2c");
    bad("wiring.bus = [{ id = \"spi\", kind = \"spi\", sclk = 11, mosi = 12 }]\nwiring.part = [{ id = \"sd\", chip = \"sdcard\", bus = \"spi\", cs = 13 }, { id = \"lcd\", chip = \"st7789\", panel = \"ST7789\", bus = \"spi\", cs = 13, dc = 14 }]", "parts sd and lcd: one `cs` on bus spi");
    bad(r#"wiring.key = [{ id = "boot", expander = "io", input = 1 }]"#, "`pin` does not go with `expander`");
    bad(r#"wiring.key = [{ id = "boot", encoder = [3, 4], latch = true }]"#, "exclude each other");
    bad(r#"wiring.wire = [[9, 10], [10, 11]]"#, "wire [10, 11]: pin 10 twice");
    bad(r#"wiring.wire = [[9]]"#, "from a pin to another");
    bad(r#"wiring.input = [{ to = "gpio9", from = 3 }, { to = "gpio9", from = 4 }]"#, "input to \"gpio9\" twice");
    // members a part does not follow
    bad(r#"wiring.part = [{ id = "amp", chip = "ns4150b", supply = "gpio3" }]"#, "part amp: `supply`: ns4150b");
    bad("wiring.bus = [{ id = \"i2s\", kind = \"i2s\", bclk = 11, ws = 12, dout = 13 }]\nwiring.part = [{ id = \"codec\", chip = \"es8311\", bus = \"i2c\", address = 0x18, i2s = \"i2s\", dout = 13 }, { id = \"pa\", chip = \"ns4150b\", after = \"codec\" }]", "part pa: ns4150b is off");
    bad(r#"wiring.part = [{ id = "rtc", int = 3 }]"#, "part rtc: `int`");
    bad(r#"wiring.part = [{ id = "rtc", variant = "bm8563b" }]"#, "`variant`");
    bad(r#"wiring.part = [{ id = "rtc", address = 0x80 }]"#, "0x08 to 0x77");
    bad(r#"wiring.part = [{ id = "rtc", hook = "flip_flop" }]"#, "exclude each other");
    bad(r#"wiring.part = [{ id = "none", omit = true }]"#, "no such entry");
    bad(r#"wiring.part = [{ id = "rtc", omit = "yes" }]"#, "`omit` is `true`");
    bad(r#"wiring.part = [{ chip = "bm8563" }]"#, "wiring.part: every entry needs its `id`");
    bad(r#"wiring.bus = [{ id = "i2c", mosi = 3 }]"#, "kind i2c has no `mosi`");
}

/// The wiring of a data-built board answers as the trait says: what it watches, its load.
#[test]
fn watched_pins_are_the_pins_its_lines_read() {
    let text = TOML.replace("amp = { from = \"io.p1\", pull = \"up\" }", "amp = { from = \"gpio21\", active = \"low\" }");
    let family: &'static Family = Box::leak(Box::new(Family::parse(&text).unwrap()));
    let spec = family.devices[0].wiring.as_ref().unwrap();
    let parts = wiring::Parts { ids: vec!["io", "rtc", "ff"], power: vec![None; 3], expander: vec![None; 3], touch: vec![None; 3], rtc: vec![None; 3], hook: vec![None, None, Some(0)], hook_outs: vec![&["q"]], int: vec![false; 3], outs: vec![None; 3], display: None };
    let c = wiring::Compiler::new(spec, &parts, vec!["talk"]);
    let w = wiring::DataWiring::new(&c, vec![Box::new(FlipFlop::default())], vec![(7, false)], Vec::new(), Vec::new(), Default::default(), Vec::new(), Vec::new(), Vec::new(), None, Vec::new()).unwrap();
    assert_eq!(w.watched_pins(), 1 << 21);
    assert_eq!(w.load_ma(&crate::Rails { backlight: 0.5, ..Default::default() }), 70.0 + 85.0 * 0.5);
}

/// Every chip the registry lists is made from a part that names it, with the roles it plays.
#[test]
fn every_registered_chip_is_made() {
    use super::registry::{make, CHIPS};
    for &name in CHIPS {
        if ["microphone", "sdcard"].contains(&name) { continue; }
        let p = PartSpec { id: "x".into(), chip: name.into(), address: Some(0x38), cell_mah: Some(500.0), version: vec![1, 1, 0], ..Default::default() };
        let panel = ["ssd1306", "sh1106"].contains(&name).then(|| chips::display::spec_named("SSD1306").unwrap());
        let m = make(&p, panel, Some([240, 320])).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(!m.type_name.is_empty());
        let roles = [m.i2c.is_some(), m.power.is_some(), m.touch.is_some(), m.expander.is_some(), m.audio_in.is_some(), m.audio_out.is_some(), m.analog.is_some(), m.camera.is_some(), m.uart.is_some(), m.usb.is_some(), m.spi.is_some()];
        assert!(roles.iter().any(|r| *r), "{name} plays no role");
        if let Some(put) = &m.i2c { put(crate::I2cBus::new(1, 2), 0x38); }
    }
    let p = |variant: &str| PartSpec { id: "x".into(), chip: "es8388".into(), variant: Some(variant.into()), ..Default::default() };
    assert!(make(&p("out2"), None, None).is_ok());
    assert!(make(&p("out3"), None, None).err().unwrap().contains("one of out1, out2"));
    let gauge = PartSpec { id: "x".into(), chip: "bq27220".into(), ..Default::default() };
    assert!(make(&gauge, None, None).err().unwrap().contains("cell_mah"));
}

/// The display controllers the data may name are the models there are.
#[test]
fn every_display_model_is_named() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../chips/src/display");
    let mut dirs: Vec<String> = std::fs::read_dir(dir).unwrap().flatten().filter(|e| e.path().is_dir()).map(|e| e.file_name().into_string().unwrap())
        .filter(|n| n != "waveshare_dsi_mcu").chain(["hub75".to_string()]).collect();
    dirs.sort();
    assert_eq!(dirs, super::registry::DISPLAYS);
}

/// A GT911 on two addresses answers at the one it latched.
#[test]
fn a_chip_on_several_addresses_answers_at_the_one_it_latched() {
    use super::registry::make;
    let p = PartSpec { id: "tp".into(), chip: "gt911".into(), addresses: vec![0x5d, 0x14], latched: Some(0x14), ..Default::default() };
    let m = make(&p, None, Some([320, 240])).unwrap();
    let bus = (m.i2c.as_ref().unwrap())(crate::I2cBus::new(1, 2), 0);
    assert_eq!(bus.addresses(), [0x5d, 0x14]);
}

const PARTS_TOML: &str = r##"
[common]
chip = { soc = "esp32p4", package = "ESP32-P4", flash_mb = 16, psram_mb = 32 }
look = { width = 10.0, height = 10.0, corner = 1.0, color = "#000", screen = [0.0, 0.0, 0.0, 0.0], pixels = [1024, 600] }

[common.wiring]
outputs = ["red"]
bus = [
  { id = "i2c", kind = "i2c", sda = 7, scl = 8 },
  { id = "dsi", kind = "dsi" },
  { id = "modem", kind = "uart", tx = 12, rx = 11 },
  { id = "spi", kind = "spi", sclk = 1, mosi = 2, miso = 3 },
]
part = [
  { id = "io", chip = "tca9554", bus = "i2c", address = 0x20 },
  { id = "rtc", chip = "pcf85063a", bus = "i2c", address = 0x51 },
  { id = "led", chip = "lp5562", bus = "i2c", address = 0x30 },
  { id = "lcd", chip = "ek79007", bus = "dsi", panel = "EK79007" },
  { id = "4g", chip = "nt26", bus = "modem", supply = "io.p1", uart_lines = [{ name = "mrdy", pin = 9 }, { name = "srdy", pin = 10, by = "part" }] },
  { id = "lora", chip = "sx1262", bus = "spi", cs = { all = [4, "io.p2"] }, busy = 5 },
]
input = [{ to = "gpio20", from = { from = "rtc.int", pull = "up" } }, { to = "gpio21", from = { any = ["gpio22", "io.p3"] } }]
coprocessor = { soc = "esp32c6", enable = "io.p4", sdio_slot = 1, flash_mb = 4 }

[common.wiring.lines]
red = "led.r"

[[device]]
id = "a"
title = "A"
summary = "the parts on other buses"
"##;

/// Parts on a UART, an SPI bus and DSI, a co-processor, a chip's interrupt and outputs, and lines
/// that read SoC pins.
#[test]
fn parts_beyond_i2c_and_lines_that_read_soc_pins() {
    let family: &'static Family = Box::leak(Box::new(Family::parse(PARTS_TOML).unwrap()));
    let mut board = build(&family.devices[0], &[]).unwrap();
    assert!(board.display_chip.is_some(), "the DSI panel is the board's display");
    assert_eq!((board.uarts.len(), board.uarts[0].soc_tx, board.uarts[0].lines.len()), (1, 12, 2));
    assert_eq!(board.rails.outputs, vec![("red", 0.0)]);
    assert!(board.input_levels().contains(&(20, true)), "the clock's INT is released");
    assert!(board.input_levels().contains(&(21, false)), "GPIO22 floats and P3 is an input: neither is asserted");
    board.lines.out_enable |= 1 << 22;
    board.lines.out_level |= 1 << 22;
    board.refresh();
    assert!(board.input_levels().contains(&(21, true)), "the SoC drives GPIO22 high");
    // the expander's P1 (an input, nothing drives it) does not supply the modem; P4 floats
    assert!(!board.wiring.uart_power(&board.rails));
    assert!(!board.wiring.coprocessor_enable());
    assert_eq!(board.wiring.watched_pins(), 1 << 4 | 1 << 22, "the select's and the input's SoC pins");
}

const AMP_TOML: &str = r##"
[common]
chip = { soc = "esp32s3", package = "ESP32-S3", flash_mb = 8, psram_mb = 0 }
look = { width = 10.0, height = 10.0, corner = 1.0, color = "#000", screen = [0.0, 0.0, 0.0, 0.0], pixels = [0, 0] }

[common.wiring]
bus = [{ id = "i2c", kind = "i2c", sda = 1, scl = 2 }, { id = "i2s", kind = "i2s", bclk = 3, ws = 4, dout = 10, din = 11 }]
part = [
  { id = "codec", chip = "es8311", bus = "i2c", address = 0x18, i2s = "i2s", dout = 10, din = 11 },
  { id = "amp", after = "codec", enable = 5 },
]

[[device]]
id = "a"
title = "A"
summary = "a codec and an amplifier without a model"

[[device]]
id = "b"
title = "B"
summary = "an I2S DAC and an amplifier with a supply"
wiring.part = [{ id = "codec", omit = true }, { id = "dac", chip = "max98357a", i2s = "i2s", dout = 10 }, { id = "amp", after = "dac", supply = 6 }]
"##;

/// An amplifier's enable switches what comes out of it, never the codec before it: the codec
/// keeps its registers, its supply and its capture side.
#[test]
fn an_amplifier_s_lines_never_reset_the_codec() {
    use esp_periph::i2c::I2cDevice;
    let family: &'static Family = Box::leak(Box::new(Family::parse(AMP_TOML).unwrap()));
    let mut board = build(&family.devices[0], &[]).unwrap();
    let mut codec = board.i2c_devices().into_iter().find(|d| d.1 == 0x18).unwrap().2;
    let reg = |d: &mut Box<dyn I2cDevice>, r: u8, v: Option<u8>| -> u8 {
        assert!(d.start(false));
        d.write(r);
        let out = match v { Some(v) => { d.write(v); v } None => { d.start(true); d.read() } };
        d.stop();
        out
    };
    reg(&mut codec, 0x17, Some(0xab));
    let pin = |board: &mut crate::Board, level: bool| {
        board.lines.out_enable |= 1 << 5;
        if level { board.lines.out_level |= 1 << 5 } else { board.lines.out_level &= !(1 << 5) }
        board.refresh();
    };
    pin(&mut board, true);
    pin(&mut board, false);
    assert!(board.rails.audio_out_power && board.rails.audio_in_power, "the codec stays supplied");
    assert_eq!(reg(&mut codec, 0x17, None), 0xab, "and keeps its registers");

    // a DAC that plays at once: the amplifier's enable and supply decide what is heard
    let mut board = build(&family.devices[1], &[]).unwrap();
    let play = |board: &mut crate::Board| { let mut s = [1000i16, 1000]; board.i2s_output(10, 16_000, 2, &mut s); s[0] };
    assert_eq!(play(&mut board), 0, "the enable floats: the amplifier is off");
    pin(&mut board, true);
    assert_eq!(play(&mut board), 0, "enabled, but GPIO 6 does not supply it");
    board.lines.out_enable |= 1 << 6;
    board.lines.out_level |= 1 << 6;
    board.refresh();
    assert_eq!(play(&mut board), 1000, "supplied and enabled: the DAC's sound goes through");
    // a PWM signal on the enable is at the level it has most of the period
    board.pwm_changed(5, Some((1000.0, 0.25)));
    assert_eq!(play(&mut board), 0);
    board.pwm_changed(5, Some((1000.0, 1.0)));
    assert_eq!(play(&mut board), 1000, "full duty is on");
}

/// A codec's analog supply silences it both ways and leaves it its registers; its supply takes both.
#[test]
fn an_analog_supply_silences_a_codec_that_goes_on_answering() {
    let run = |member: &str| {
        let text = AMP_TOML.replacen("din = 11 },\n  { id = \"amp\"", &format!("din = 11, {member} = \"gpio7\" }},\n  {{ id = \"amp\""), 1);
        assert!(text.contains(member));
        let family: &'static Family = Box::leak(Box::new(Family::parse(&text).unwrap()));
        let mut board = build(&family.devices[0], &[]).unwrap();
        let mut codec = board.i2c_devices().into_iter().find(|d| d.1 == 0x18).unwrap().2;
        // GPIO 5 is the amplifier's enable
        board.lines.out_enable |= 1 << 7 | 1 << 5;
        board.lines.out_level |= 1 << 7 | 1 << 5;
        board.refresh();
        // power up, DAC and ADC on, both volumes 0 dB
        for (r, v) in [(0x00, 0x80), (0x01, 0x3f), (0x0d, 0x01), (0x0e, 0x02), (0x12, 0x00), (0x14, 0x10), (0x32, 0xbf), (0x17, 0xbf)] {
            assert!(codec.start(false));
            codec.write(r);
            codec.write(v);
            codec.stop();
        }
        let heard = |board: &mut crate::Board| {
            board.mic_input(16_000, &[8000; 64]);
            let mut s = [1000i16, 1000];
            board.i2s_output(10, 16_000, 2, &mut s);
            (s[0] != 0, board.i2s_input(11, 16_000, 2, 16).is_some_and(|s| s.iter().any(|&s| s != 0)))
        };
        assert_eq!(heard(&mut board), (true, true), "{member} on");
        board.lines.out_level &= !(1 << 7);
        board.refresh();
        let (off, answers) = (heard(&mut board), codec.start(false));
        codec.stop();
        board.lines.out_level |= 1 << 7;
        board.refresh();
        assert!(codec.start(false));
        codec.write(0x32);
        codec.start(true);
        (off, answers, codec.read())
    };
    assert_eq!(run("analog_supply"), ((false, false), true, 0xbf));
    assert_eq!(run("supply"), ((false, false), false, 0));
}

/// A line's pull holds it while nothing drives its pin, a model's enable switches its output, and
/// the board's load is its base and every term.
#[test]
fn pulls_enables_and_loads_of_the_data() {
    let text = AMP_TOML.replace("{ id = \"amp\", after = \"codec\", enable = 5 },", "{ id = \"amp\", chip = \"ns4150b\", after = \"codec\", enable = 5 },\n  { id = \"sd\", chip = \"sdcard\", bus = \"spi\", cs = 12, supply = { from = \"gpio6\", pull = \"up\" } },")
        .replace("[common.wiring]\nbus = [", "[common.wiring]\nload = { base_ma = 50, terms = [{ of = \"gpio7\", ma = 20 }, { of = \"gpio8\", ma = 7, on_ma = 1 }] }\nbus = [{ id = \"spi\", kind = \"spi\", sclk = 13, mosi = 14 }, ")
        .replace("{ id = \"amp\", after = \"dac\", supply = 6 }", "{ id = \"amp\", after = \"dac\" }");
    let family: &'static Family = Box::leak(Box::new(Family::parse(&text).unwrap()));
    let mut board = build(&family.devices[1], &[]).unwrap();
    let pins = |board: &mut crate::Board, enable: u64, out: u64| { board.lines.out_enable = enable; board.lines.out_level = out; board.refresh(); };
    assert!(board.rails.card_power, "GPIO 6 floats: its pull-up supplies the card");
    pins(&mut board, 1 << 6, 0);
    assert!(!board.rails.card_power);
    let play = |board: &mut crate::Board| { let mut s = [1000i16, 1000]; board.i2s_output(10, 16_000, 2, &mut s); s[0] };
    pins(&mut board, 1 << 5, 0);
    assert_eq!(play(&mut board), 0, "CTRL low: the NS4150B is off");
    pins(&mut board, 1 << 5, 1 << 5);
    assert_ne!(play(&mut board), 0);
    assert_eq!(board.wiring.load_ma(&board.rails), 50.0);
    pins(&mut board, 3 << 7, 3 << 7);
    assert_eq!(board.wiring.load_ma(&board.rails), 50.0 + 20.0 + 8.0);
}

/// A microphone hears nothing while no clock is on its pins.
#[test]
fn a_part_without_its_clock_is_silent_on_the_board() {
    use esp_soc::board::{I2sPins, I2sSide};
    let text = AMP_TOML.replace("{ id = \"amp\", after = \"dac\", supply = 6 }", "{ id = \"amp\", after = \"dac\" }, { id = \"mic\", chip = \"inmp441\", i2s = \"i2s\", din = 11 }");
    let family: &'static Family = Box::leak(Box::new(Family::parse(&text).unwrap()));
    let mut board = build(&family.devices[1], &[]).unwrap();
    assert!(board.i2s_input(11, 16_000, 2, 4).is_some(), "no pins reported: taken as clocked");
    board.i2s_pins(&I2sPins { unit: 0, tx: false, side: I2sSide { pdm: false, slave: false, loopback: false, rate: 16_000, bck_hz: 512_000 }, clocks: Vec::new() });
    assert!(board.i2s_input(11, 16_000, 2, 4).is_none());
}

/// A DAC's output is on the pad `analog` names, and what firmware writes to it moves the pad.
#[test]
fn an_analog_output_drives_its_pad() {
    let dac = "[[device]]\nid = \"a\"\nwiring.part = [{ id = \"dac\", chip = \"mcp4725\", bus = \"i2c\", address = 0x60 }]\nwiring.analog = [{ pin = 5, from = \"dac.vout\" }]";
    let family: &'static Family = Box::leak(Box::new(Family::parse(&TOML.replacen("[[device]]\nid = \"a\"", dac, 1)).unwrap()));
    let mut board = build(&family.devices[0], HOOKS).unwrap();
    board.i2c_controllers = 1;
    assert_eq!((board.analog_levels(), board.analog_changes()), (vec![(5, 1.65)], vec![(5, 1.65)]), "half scale at first");
    let (_, _, mut chip) = board.i2c_devices().into_iter().find(|e| e.1 == 0x60).unwrap();
    assert!(chip.start(false) && chip.write(0x04) && chip.write(0x00));
    chip.stop();
    assert_eq!((board.analog_changes(), board.analog_changes()), (vec![(5, 0.825)], vec![]));
}

/// A codec that hears its own output on its right input, at the 0 dB xiaozhi's
/// `Es8388AudioCodec` sets for a reference: the level is that of the board's resistors.
#[test]
fn a_wired_reference_is_as_loud_as_the_board_s_resistors_leave_it() {
    let heard = |resistors: &str| {
        let text = TOML.replace("  { id = \"rtc\"", &format!("  {{ id = \"codec\", chip = \"es8388\", variant = \"out1\", bus = \"i2c\", address = 0x10, din = 11, dout = 10, echo_of = \"codec\", echo_inputs = [2]{resistors} }},\n  {{ id = \"rtc\""));
        let family: &'static Family = Box::leak(Box::new(Family::parse(&text).unwrap()));
        let mut board = build(&family.devices[0], HOOKS).unwrap();
        let mut codec = board.i2c_devices().into_iter().find(|d| d.1 == 0x10).unwrap().2;
        // esp_codec_dev's es8388 open and enable, 16-bit I2S, volumes 0 dB; then MicAmp left 24 dB, right 0
        for (r, v) in [(25, 0x00), (1, 0x50), (2, 0x00), (4, 0x3c), (0, 0x12), (23, 0x18), (24, 0x02), (38, 0x00), (39, 0x90), (42, 0x90), (43, 0x80), (27, 0), (26, 0),
                       (46, 0x1e), (47, 0x1e), (10, 0x00), (11, 0x02), (12, 0x0c), (13, 0x02), (16, 0), (17, 0), (3, 0x00), (9, 0xb0)] {
            assert!(codec.start(false));
            codec.write(r);
            codec.write(v);
            codec.stop();
        }
        let mut s = [10_000i16, 10_000];
        board.i2s_output(10, 16_000, 2, &mut s);
        assert_eq!(s[0], 10_000);
        board.i2s_input(11, 16_000, 2, 1).unwrap()[1]
    };
    assert_eq!(heard(", echo_series = 0"), 10_000, "a direct wire: 1 V rms out, 1 V rms full scale in");
    assert_eq!(heard(", echo_series = 20_000"), 5_000, "the input's 20k takes half");
    assert_eq!(heard(", echo_series = 10_000, echo_shunt = 20_000"), 5_000);
    assert_eq!(heard(""), 521, "the usual divider");
}
