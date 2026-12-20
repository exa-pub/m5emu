//! Guition JC4880P443 (JC4880P443C_I_W): a 4.3" 480 × 800 IPS panel on an ST7701S (MIPI-DSI, two
//! lanes) with a GT911 touch panel, Guition's JC-ESP32P4-M3 module (an ESP32-P4 with 32 MB PSRAM
//! and 16 MB flash, an ESP32-C6 on SDIO for Wi-Fi), an ES8311 codec into an NS4150, an analog
//! microphone, a microSD slot, an RS-485 transceiver and an IP5306 charger.
//!
//! | GPIO | wired to                      | GPIO | wired to                            |
//! | ---- | ----------------------------- | ---- | ----------------------------------- |
//! | 7, 8 | I2C SDA, SCL (GT911 0x5D, ES8311 0x18) | 13, 12, 10 | I2S MCLK, BCLK, LRCK   |
//! | 9, 48 | I2S data to and from the ES8311 | 11 | amplifier enable (high = on)        |
//! | 5    | LCD reset                     | 23   | LCD backlight (high = lit)          |
//! | 3    | GT911 reset                   | 54   | ESP32-C6 reset (SDIO 14..19, slot 1)|
//! | 35   | BOOT key                      | 26   | LED                                 |
//!
//! Pins from the community's hardware-checked map (ultramcu's `guition-jc4880p443c-i-w`
//! README, from the vendor's schematic sheets: backlight a plain GPIO, the C6's SDIO pins and
//! reset, the ES8311's I2S and the amplifier's enable) and jtenniswood's `esphome-media-player`
//! device; the panel 480 × 800 portrait.
//!
//! The camera is an OV02C10 on the MIPI-CSI connector, one data lane, its SCCB on the same I2C bus
//! at 0x36, with no reset or power-down line: Guition's factory demo source (guitionofficial/P4-series
//! c2dfeca9, `JC4880P443C_I_W/.../1-Demo/idf_examples/ESP-IDF_5.5.4/esp_brookesia_phone`:
//! `sdkconfig` `CONFIG_EXAMPLE_MIPI_CSI_SCCB_I2C_SCL_PIN=8`, `_SDA_PIN=7`, `_RESET_PIN=-1`,
//! `_PWDN_PIN=-1`, `CONFIG_CAMERA_OV02C10_MIPI_RAW10_1288X728_30FPS`, its `ov02c10.c` format
//! `MIPI_1lane_24Minput_RAW10_1288x728_30fps`).
//!
//! Not modelled: the RS-485 transceiver, the IP5306, the LED. Guesses (in the README's
//! discrepancies): the GT911's interrupt line is left unconnected (no source names it); that every
//! board carries the camera (the factory demo expects it; no schematic sheet at hand shows it).
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, Shared, Wiring};
use chips::audio::es8311::{self, Es8311};
use chips::audio::ns4150b::Ns4150b;
use chips::camera::ov02c10::{self, Ov02c10};
use chips::display::{st7701s::ST7701S_DSI_480X800, Panel};
use chips::touch::gt911::{self, Gt911, Gt911At, Variant};
use esp_soc::coproc::CoprocessorWiring;
use chips::storage::sdcard::SdCard;
use std::sync::OnceLock;

pub const PIN_LCD_RST: u8 = 5;
pub const PIN_I2C_SDA: u8 = 7;
pub const PIN_I2C_SCL: u8 = 8;
pub const PIN_I2S_DOUT: u8 = 9;
pub const PIN_PA: u8 = 11;
pub const PIN_BACKLIGHT: u8 = 23;
pub const PIN_BOOT: u8 = 35;
pub const PIN_I2S_DIN: u8 = 48;
pub const PIN_C6_RESET: u8 = 54;

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct Jc4880Wiring { amp: Shared<Ns4150b> }
impl Wiring for Jc4880Wiring {
    /// The backlight, the panel's reset and the amplifier's enable are SoC pins.
    fn rails(&self, lines: &Lines) -> Rails {
        let pa = lines.driven(PIN_PA) == Some(true);
        self.amp.lock().unwrap().set_ctrl(pa);
        Rails { powered: true, panel_power: true, backlight: lines.average(PIN_BACKLIGHT, 0.0),
                panel_reset: lines.driven(PIN_LCD_RST) == Some(false), outputs: vec![("speaker", pa as u8 as f64)], ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_BACKLIGHT | 1 << PIN_LCD_RST | 1 << PIN_PA }
    fn load_ma(&self, r: &Rails) -> f64 { 200.0 + 200.0 * r.backlight }
}

/// The TF socket on SD slot 0's IO MUX pins, four data lines: CLK 43, CMD 44, D0..D3 39..42
/// (guitionofficial/P4-series c2dfeca9, `JC4880P443C_I_W/.../5-Schematic/3_ESP32-P4.png`; the
/// Arduino `mp3_player.ino` L11-16). TF_VCC comes from ESP_LDO_VO4 through an AO3401 whose gate a
/// 10K resistor holds low, GPIO 45's link to it not fitted (`6_CODEC&TFCARD.png`): always on.
pub const SD_PINS: board_kit::SdPins = board_kit::SdPins { clk: 43, cmd: 44, data: [39, 40, 41, 42] };

pub fn board() -> Board {
    let panel = shared(Panel::new(ST7701S_DSI_480X800));
    let touch = shared(Gt911::new(Variant::Gt911, 480, 800));
    let (codec, amp) = (shared(Es8311::new()), shared(Ns4150b::new()));
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(gt911::ADDRESS, &shared(Gt911At::new(&touch, gt911::ADDRESS)))
        .chip(gt911::ADDRESS_BACKUP, &shared(Gt911At::new(&touch, gt911::ADDRESS_BACKUP))).chip(es8311::address(false), &codec);
    let camera = shared(Ov02c10::new());
    let i2c = i2c.chip(ov02c10::ADDRESS, &camera);
    Board::new(family().device("jc4880p443"), Jc4880Wiring { amp: amp.clone() }).with_display(&panel).with_touch(&touch, None, 480, 800)
        .with_i2c(i2c).with_camera(&camera, None, None).with_key("boot", PIN_BOOT)
        .with_audio_chip_out_then(PIN_I2S_DOUT, &codec, &amp).with_audio_chip_in(PIN_I2S_DIN, &codec)
        .with_coprocessor(CoprocessorWiring { soc: "esp32c6", enable_pin: PIN_C6_RESET, sdio_slot: 1, flash_mb: 4 })
        .with_sd_card(SD_PINS, Some(SdCard::formatted(64)))
        .ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("jc4880p443"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
