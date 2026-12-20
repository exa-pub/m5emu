//! Guition JC1060P470 (JC1060P470C_I_W): a 7" 1024 × 600 IPS panel on a JD9165 (MIPI-DSI, two
//! lanes) with a GT911 touch panel, an ESP32-P4 (32 MB PSRAM in the package, 16 MB flash), an
//! ESP32-C6 on SDIO for Wi-Fi (ESP-Hosted), an ES8311 codec into an NS4150, a microphone, an
//! RX8025T RTC, an IP5306 charger, a microSD slot and a WS2812.
//!
//! | GPIO | wired to                      | GPIO | wired to                            |
//! | ---- | ----------------------------- | ---- | ----------------------------------- |
//! | 7, 8 | I2C SDA, SCL (GT911, ES8311 0x18) | 13, 12, 10 | I2S MCLK, BCLK, LRCK         |
//! | 9, 11 | I2S data to and from the ES8311 | 23 | LCD backlight (PWM, high = lit)      |
//! | 5    | LCD reset                     | 22, 21 | GT911 reset, interrupt            |
//! | 54   | ESP32-C6 enable               | 14..19 | SDIO to the C6 (slot 1)           |
//! | 35   | BOOT key                      |      |                                     |
//!
//! Pins from Guition's package (`JC1060P470C_I_W.zip`: the board support's
//! `esp32_p4_function_ev_board.h` with I2C 7/8, I2S 13/12/10/9/11, backlight 23; the JD9165
//! driver's init), ESPHome's `mipi_dsi` model JC1060P470 (reset on GPIO 5) and
//! jtenniswood's `esphome-media-player` device (the C6's reset on 54 and its SDIO pins, the GT911's
//! reset 22 and interrupt 21).
//!
//! Not modelled: the RX8025T, the IP5306, the microSD slot, the WS2812, the backlight's PWM (the
//! P4's LEDC has no model: the backlight is on). Guesses (in the README's
//! discrepancies): the GT911's factory configuration is taken to report 800 × 480 (the vendor's
//! firmware maps its points onto the 1024 × 600 glass as if they were: with the glass's own size
//! a tap lands 1.28 times too far right and down); the amplifier is taken to be on (its CTRL is
//! GPIO 20 in both of Guition's images, GPIO 11 in a community configuration); the glass is the
//! JD9165's 1024 × 600 as the driver scans it.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, Wiring};
use chips::audio::es8311::{self, Es8311};
use chips::display::{jd9165::JD9165, Panel};
use chips::touch::gt911::{self, Gt911, Gt911At, Variant};
use esp_soc::coproc::CoprocessorWiring;
use chips::storage::sdcard::SdCard;
use std::sync::OnceLock;

pub const PIN_LCD_RST: u8 = 5;
pub const PIN_I2C_SDA: u8 = 7;
pub const PIN_I2C_SCL: u8 = 8;
pub const PIN_I2S_DOUT: u8 = 9;
pub const PIN_I2S_DIN: u8 = 11;
pub const PIN_BOOT: u8 = 35;
pub const PIN_C6_ENABLE: u8 = 54;

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct GuitionP4Wiring;
impl Wiring for GuitionP4Wiring {
    /// The panel's reset is a SoC pin. Its backlight is LEDC's PWM on GPIO 23, which m5emu's P4
    /// does not drive onto the pin: it is taken as on.
    fn rails(&self, lines: &Lines) -> Rails {
        Rails { powered: true, panel_power: true, backlight: 1.0, panel_reset: lines.driven(PIN_LCD_RST) == Some(false), ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_LCD_RST }
    fn load_ma(&self, r: &Rails) -> f64 { 200.0 + 300.0 * r.backlight }
}

/// The TF socket on SD slot 0's IO MUX pins, four data lines: CLK 43, CMD 44, D0..D3 39..42 (P4
/// pins 80-84 and 86, guitionofficial/P4-series c2dfeca9, `JC1060P470C_I_W/.../5-Schematic/3_ESP32-P4.png`),
/// supplied straight from ESP_LDO_VO4 without a switch (`4_CONN.png`), no card detect.
pub const SD_PINS: board_kit::SdPins = board_kit::SdPins { clk: 43, cmd: 44, data: [39, 40, 41, 42] };

pub fn board() -> Board {
    let panel = shared(Panel::new(JD9165));
    let touch = shared(Gt911::new(Variant::Gt911, 1024, 600).with_factory_output(800, 480));
    let codec = shared(Es8311::new());
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(gt911::ADDRESS, &shared(Gt911At::new(&touch, gt911::ADDRESS)))
        .chip(gt911::ADDRESS_BACKUP, &shared(Gt911At::new(&touch, gt911::ADDRESS_BACKUP))).chip(es8311::address(false), &codec);
    Board::new(family().device("jc1060p470"), GuitionP4Wiring).with_display(&panel).with_touch(&touch, None, 1024, 600)
        .with_i2c(i2c).with_key("boot", PIN_BOOT)
        .with_audio_chip_out(PIN_I2S_DOUT, &codec).with_audio_chip_in(PIN_I2S_DIN, &codec)
        .with_coprocessor(CoprocessorWiring { soc: "esp32c6", enable_pin: PIN_C6_ENABLE, sdio_slot: 1, flash_mb: 4 })
        .with_sd_card(SD_PINS, Some(SdCard::formatted(64)))
        .ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("jc1060p470"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
