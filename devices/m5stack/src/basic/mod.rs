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
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, SpiBus, Wiring};
use std::sync::OnceLock;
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

#[derive(Clone, Copy, PartialEq, Eq, Debug, emu_snap::Snap)]
pub enum Model { Basic, Gray, M5go, Fire }

#[derive(emu_snap::Snap)]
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

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

fn id(model: Model) -> &'static str { match model { Model::Basic => "core-basic", Model::Gray => "core-gray", Model::M5go => "m5go", Model::Fire => "fire" } }

pub fn board(model: Model) -> Board {
    let pmic = shared(Ip5306::new());
    let mut i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(0x75, &pmic);
    let spi = SpiBus::new(PIN_SCLK, PIN_MOSI, Some(PIN_MISO)).panel(ILI9342C, PIN_LCD_CS, PIN_LCD_DC).card(PIN_SD_CS, Some(SdCard::formatted(64)));
    let mut board = Board::new(family().device(id(model)), CoreWiring).with_pmic(&pmic).with_key("A", PIN_KEY_A).with_key("B", PIN_KEY_B).with_key("C", PIN_KEY_C).with_speaker(PIN_SPEAKER);
    if model != Model::Basic { let imu = shared(Mpu6886::new()); i2c = i2c.chip(0x68, &imu); board = board.with_imu(&imu); }
    if matches!(model, Model::M5go | Model::Fire) { board = board.with_strip("side", PIN_LEDS, LED_COUNT); }
    board.with_i2c(i2c).with_spi(spi).ready()
}

pub fn devices() -> Vec<Device> {
    let dev = |model: Model, build: fn() -> Board| Device { info: family().device(id(model)), build: Box::new(build) };
    vec![dev(Model::Basic, || board(Model::Basic)), dev(Model::Gray, || board(Model::Gray)), dev(Model::M5go, || board(Model::M5go)), dev(Model::Fire, || board(Model::Fire))]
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
        board_kit::check_family(family(), &devices());
        for d in devices() {
            let b = (d.build)();
            assert_eq!(parse_json(&b.host_info()).unwrap().get("id").and_then(|j| j.as_str()), Some(d.id()));
            assert!(parse_json(&format!("{{{}}}", b.host_state())).is_ok());
        }
    }
}
