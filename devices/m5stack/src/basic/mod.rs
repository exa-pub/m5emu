//! The first M5Stack cores — Basic, Gray, M5GO, Fire: an ESP32-D0WDQ6 with 16 MB flash, a
//! 320 × 240 ILI9342C on VSPI shared with the microSD slot, three push keys under the screen,
//! a speaker on the DAC pin and an IP5306 for the battery. Gray adds an IMU; M5GO and Fire
//! add ten SK6812 LEDs in the base and a microphone; Fire adds PSRAM.
//!
//! | GPIO | wired to            | GPIO | wired to                              |
//! | ---- | ------------------- | ---- | ------------------------------------- |
//! | 4    | microSD CS          | 25   | speaker (DAC1, through an amplifier)  |
//! | 14   | LCD CS              | 27   | LCD D/C                               |
//! | 15   | SK6812 data (M5GO)  | 32   | LCD backlight (high = on, PWM dims)   |
//! | 18   | SPI SCK             | 33   | LCD reset (low = reset)               |
//! | 19   | SPI MISO            | 34   | microphone (analogue, M5GO / Fire)    |
//! | 21   | I2C SDA             | 37, 38, 39 | keys C, B, A (low = pressed)    |
//! | 22   | I2C SCL             | 23   | SPI MOSI                              |
//!
//! The red key on the side belongs to the IP5306: a click switches the board on, two clicks
//! switch it off. Nothing else is switched by a chip here: the display is powered whenever the
//! board is, and firmware resets it and lights it with two pins.
use board_kit::{rect, shared, Board, ChipInfo, Device, DeviceInfo, I2cBus, KeyKind, KeyLook, LampLook, Lines, Look, Package, Rails, SpiBus, Wiring};
use chips::power::ip5306::Ip5306;
use chips::motion::mpu6886::Mpu6886;
use chips::display::ILI9342C;
use chips::storage::sdcard::SdCard;

pub const PIN_SD_CS: u8 = 4;
pub const PIN_LCD_CS: u8 = 14;
pub const PIN_LEDS: u8 = 15;
pub const PIN_SCLK: u8 = 18;
pub const PIN_MISO: u8 = 19;
pub const PIN_I2C_SDA: u8 = 21;
pub const PIN_I2C_SCL: u8 = 22;
pub const PIN_MOSI: u8 = 23;
pub const PIN_SPEAKER: u8 = 25;
pub const PIN_LCD_DC: u8 = 27;
pub const PIN_BACKLIGHT: u8 = 32;
pub const PIN_LCD_RESET: u8 = 33;
pub const PIN_KEY_C: u8 = 37;
pub const PIN_KEY_B: u8 = 38;
pub const PIN_KEY_A: u8 = 39;
pub const LED_COUNT: usize = 10;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Model { Basic, Gray, M5go, Fire }

struct CoreWiring;
impl Wiring for CoreWiring {
    fn rails(&self, lines: &Lines) -> Rails {
        Rails { panel_reset: lines.driven(PIN_LCD_RESET) == Some(false), backlight: lines.average(PIN_BACKLIGHT, 0.0), ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { (1 << PIN_LCD_RESET) | (1 << PIN_BACKLIGHT) }
    /// The IPS panel's own pull-up holds the reset line high while the SoC does not drive it;
    /// with the older glass the line floats low. Display drivers sample that to tell the two apart.
    fn inputs(&self, _: &Rails, panel: Option<&chips::display::PanelSpec>) -> Vec<(u8, bool)> { vec![(PIN_LCD_RESET, panel.is_none_or(|p| p.ips))] }
}

fn info(model: Model) -> DeviceInfo {
    let (id, title, summary, color, psram_mb) = match model {
        Model::Basic => ("core-basic", "M5Stack Basic", "IP5306, ILI9342C, microSD, three keys, speaker on the DAC", "#3a3d42", 0),
        Model::Gray => ("core-gray", "M5Stack Gray", "IP5306, MPU6886, ILI9342C, microSD, three keys, speaker on the DAC", "#8d9197", 0),
        Model::M5go => ("m5go", "M5GO", "IP5306, MPU6886, ILI9342C, microSD, three keys, speaker on the DAC, 10 SK6812 LEDs", "#e9e9e6", 0),
        Model::Fire => ("fire", "M5Stack Fire", "IP5306, MPU6886, 8 MB PSRAM, ILI9342C, microSD, three keys, speaker on the DAC, 10 SK6812 LEDs", "#26282c", 8),
    };
    let key = |id, x: f32| KeyLook { id, label: id, kind: KeyKind::Push, at: rect(x, 44.6, 9.0, 4.6), touch: None };
    let mut lamps = Vec::new();
    let mut parts = vec!["power", "battery", "sd", "speaker", "wifi"];
    if model != Model::Basic { parts.push("imu"); }
    if matches!(model, Model::M5go | Model::Fire) {
        parts.push("leds");
        // LEDs 0..4 run down the right side, 5..9 back up the left
        for n in 0..LED_COUNT {
            let (x, row) = if n < 5 { (54.6, n) } else { (-2.0, 9 - n) };
            lamps.push(LampLook { source: format!("strip:side:{n}"), at: rect(x, 8.0 + row as f32 * 8.4, 1.4, 5.0), color: "" });
        }
    }
    DeviceInfo {
        id, title, summary,
        chip: ChipInfo { package: Package::D0wdq6, flash_mb: 16, psram_mb },
        look: Look {
            width: 54.0, height: 54.0, corner: 5.0, color,
            screen: rect(6.6, 5.5, 40.8, 30.6), pixels: (320, 240), touch: None,
            keys: vec![key("A", 8.5), key("B", 22.5), key("C", 36.5),
                       KeyLook { id: "power", label: "PWR", kind: KeyKind::Push, at: rect(-1.0, 12.0, 1.6, 6.5), touch: None }],
            lamps,
            label: "M5STACK", label_at: (27.0, 40.5),
        },
        parts,
        panels: vec!["ILI9342C", "ILI9342C-TN"],
        expansion: { let mut pins = vec![(21, "Port A SDA"), (22, "Port A SCL"), (26, "M-Bus DAC"), (35, "M-Bus ADC"), (36, "M-Bus ADC"), (2, "M-Bus GPIO"), (5, "M-Bus GPIO"), (12, "M-Bus GPIO"), (13, "M-Bus GPIO")]; if psram_mb == 0 { pins.extend([(16, "M-Bus RXD2"), (17, "M-Bus TXD2")]); } pins },
    }
}

pub fn board(model: Model) -> Board {
    let pmic = shared(Ip5306::new());
    let mut i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(0x75, &pmic);
    let spi = SpiBus::new(PIN_SCLK, PIN_MOSI, Some(PIN_MISO)).panel(ILI9342C, PIN_LCD_CS, PIN_LCD_DC).card(PIN_SD_CS, Some(SdCard::formatted(64)));
    let mut board = Board::new(info(model), CoreWiring).with_pmic(&pmic).with_key("A", PIN_KEY_A).with_key("B", PIN_KEY_B).with_key("C", PIN_KEY_C).with_speaker(PIN_SPEAKER);
    if model != Model::Basic { let imu = shared(Mpu6886::new()); i2c = i2c.chip(0x68, &imu); board = board.with_imu(&imu); }
    if matches!(model, Model::M5go | Model::Fire) { board = board.with_strip("side", PIN_LEDS, LED_COUNT); }
    board.with_i2c(i2c).with_spi(spi).ready()
}

pub fn devices() -> Vec<Device> {
    let dev = |model: Model, aliases: &'static [&'static str], build: fn() -> Board| { let i = info(model); Device { id: i.id, aliases, title: i.title, summary: i.summary, build } };
    vec![dev(Model::Basic, &["basic", "core", "m5stack-basic"], || board(Model::Basic)),
         dev(Model::Gray, &["gray", "grey", "m5stack-gray"], || board(Model::Gray)),
         dev(Model::M5go, &["go"], || board(Model::M5go)),
         dev(Model::Fire, &["m5stack-fire"], || board(Model::Fire))]
}

#[cfg(test)]
mod tests {
    use super::*;
    use esp_soc::board::BoardModel;
    use esp_soc::json::parse_json;

    #[test]
    fn the_display_is_reset_and_lit_by_pins() {
        let mut b = board(Model::Basic);
        assert_eq!(b.rails.backlight, 0.0);
        b.gpio_output_at(0, &[], 1 << PIN_LCD_RESET, 0);
        assert!(b.rails.panel_reset);
        b.gpio_output_at(1, &[], (1 << PIN_LCD_RESET) | (1 << PIN_BACKLIGHT), (1 << PIN_LCD_RESET) | (1 << PIN_BACKLIGHT));
        assert!(!b.rails.panel_reset);
        assert_eq!(b.rails.backlight, 1.0);
        b.pwm_changed(PIN_BACKLIGHT, Some((44_100.0, 0.25)));
        assert_eq!(b.rails.backlight, 0.25);
    }

    #[test]
    fn keys_pull_their_pins_low_and_the_side_key_is_the_power_chip() {
        let mut b = board(Model::Fire);
        assert!(b.input_levels().contains(&(PIN_KEY_A, true)));
        b.host_command(&parse_json(r#"{"t":"key","name":"B","down":true}"#).unwrap()).unwrap();
        assert!(b.take_edges().iter().any(|e| e.pin == PIN_KEY_B && !e.level));
        assert_eq!(b.named_pin("c"), Some(PIN_KEY_C));
        // unplugged, two clicks of the side key switch the board off
        b.host_command(&parse_json(r#"{"t":"power","usb":false}"#).unwrap()).unwrap();
        for down in [true, false, true, false] { b.host_command(&parse_json(&format!(r#"{{"t":"key","name":"power","down":{down}}}"#)).unwrap()).unwrap(); }
        assert!(!b.powered());
    }

    #[test]
    fn the_led_bars_take_a_frame_from_their_pin() {
        let mut b = board(Model::M5go);
        let mut bits = vec![false; 24 * LED_COUNT];
        for bit in &mut bits[8..16] { *bit = true; }                // LED 0: red FFh
        b.rmt_frame(PIN_LEDS, &bits);
        assert!(b.host_state().contains("\"leds\":{\"side\":[[255,0,0],[0,0,0]"), "{}", b.host_state());
        assert!(board(Model::Basic).strips.is_empty());
    }

    #[test]
    fn every_model_describes_itself() {
        for d in devices() {
            let b = (d.build)();
            assert_eq!(parse_json(&b.host_info()).unwrap().get("id").and_then(|j| j.as_str()), Some(d.id));
            assert!(parse_json(&format!("{{{}}}", b.host_state())).is_ok());
        }
    }
}
