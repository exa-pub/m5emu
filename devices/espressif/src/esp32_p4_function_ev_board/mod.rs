//! Espressif ESP32-P4-Function-EV-Board: an ESP32-P4 with 32 MB of in-package PSRAM and 16 MB of
//! flash, a BOOT key on GPIO 35, I2C on GPIO 7/8 (ES8311 codec, GT911 touch on the panel), a 7"
//! EK79007 panel on MIPI-DSI and an ESP32-C6 for WiFi on SDIO. Modelled: the SoC, the key, the
//! panel (DCS packets and the video stream from the DSI host), the GT911 of the LCD sub-board on
//! the board's I2C bus without its INT and RST (ESP-BSP `esp32_p4_function_ev_board.h`:
//! `BSP_I2C_SDA` 7, `BSP_I2C_SCL` 8, `BSP_LCD_TOUCH_INT`/`_RST` not connected; the firmware
//! polls it), the ES8311 (I2C 0x18; I2S DOUT 9, DIN 11) and the ESP32-C6 on SD slot 1 with its
//! enable on GPIO 54 (ESP-Hosted's defaults for this board: `CONFIG_ESP_HOSTED_SDIO_GPIO_RESET_SLAVE`
//! 54, slot 1 on CLK 18, CMD 19, D0..D3 14..17), running the firmware given with `--coprocessor`.
//! The camera is the kit's SC2336 module on the MIPI-CSI connector, its SCCB on the same I2C bus
//! (0x30; ESP-IDF's `mipi_isp_dsi` example: `EXAMPLE_MIPI_CSI_CAM_SCCB_SDA_IO` 7, `_SCL_IO` 8),
//! with no reset or power-down lines (`BSP_CAMERA_RST` not connected); the module datasheet names
//! no sensor, and ESP-BSP, xiaozhi and the chatbot all try the SC2336 (and the OV5647, not modelled).
//! The backlight (GPIO 26 through the P4's LEDC, which is not modelled) is taken as on, and so is
//! the NS4150B's enable (GPIO 53).
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, SdPins, Wiring};
use chips::audio::es8311::{self, Es8311};
use chips::camera::sc2336::{self, Sc2336};
use chips::display::{ek79007::EK79007, Panel};
use chips::touch::gt911::{self, Gt911, Gt911At, Variant};
use esp_soc::coproc::CoprocessorWiring;
use chips::storage::sdcard::SdCard;
use std::sync::OnceLock;

/// the microSD socket on SD slot 0's IO MUX pins: CLK 43, CMD 44, D0..D3 39..42 (ESP-BSP `esp32_p4_function_ev_board.h`
/// `BSP_SD_*`)
pub const SD_PINS: SdPins = SdPins { clk: 43, cmd: 44, data: [39, 40, 41, 42] };

pub const PIN_BOOT: u8 = 35;
/// the ESP32-C6's enable (CHIP_PU)
pub const PIN_C6_ENABLE: u8 = 54;
pub const PIN_I2C_SDA: u8 = 7;
pub const PIN_I2C_SCL: u8 = 8;
pub const PIN_I2S_DOUT: u8 = 9;
pub const PIN_I2S_DIN: u8 = 11;

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct EvWiring;
impl Wiring for EvWiring {
    fn rails(&self, _: &Lines) -> Rails { Rails { powered: true, panel_power: true, backlight: 1.0, ..Rails::default() } }
    fn watched_pins(&self) -> u64 { 0 }
    fn load_ma(&self, _: &Rails) -> f64 { 150.0 }
}

pub fn board() -> Board { build("esp32-p4-function-ev-board") }
pub fn board_v3() -> Board { build("esp32-p4x-function-ev-board") }
fn build(id: &str) -> Board {
    let panel = shared(Panel::new(EK79007));
    let touch = shared(Gt911::new(Variant::Gt911, 1024, 600));
    let codec = shared(Es8311::new());
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(gt911::ADDRESS, &shared(Gt911At::new(&touch, gt911::ADDRESS)))
        .chip(gt911::ADDRESS_BACKUP, &shared(Gt911At::new(&touch, gt911::ADDRESS_BACKUP)))
        .chip(es8311::address(false), &codec);
    let camera = shared(Sc2336::new());
    let i2c = i2c.chip(sc2336::ADDRESS, &camera);
    Board::new(family().device(id), EvWiring).with_display(&panel).with_touch(&touch, None, 1024, 600)
        .with_i2c(i2c).with_camera(&camera, None, None).with_key("boot", PIN_BOOT)
        .with_audio_chip_out(PIN_I2S_DOUT, &codec).with_audio_chip_in(PIN_I2S_DIN, &codec)
        .with_coprocessor(CoprocessorWiring { soc: "esp32c6", enable_pin: PIN_C6_ENABLE, sdio_slot: 1, flash_mb: 4 })
        .with_sd_card(SD_PINS, Some(SdCard::formatted(64)))
        .ready()
}

pub fn devices() -> Vec<Device> {
    vec![Device { info: family().device("esp32-p4-function-ev-board"), build: Box::new(board) },
         Device { info: family().device("esp32-p4x-function-ev-board"), build: Box::new(board_v3) }]
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }

    /// DCS packets reach the panel; the DSI host's video stream becomes the picture.
    #[test]
    fn the_panel_hears_dsi_and_shows_the_stream() {
        use esp_soc::board::BoardModel;
        let mut b = board_v3();
        b.dsi_packet(0x05, &[0x11, 0], 1);
        b.dsi_packet(0x05, &[0x29, 0], 1);
        let mut frame = vec![0u8; 1024 * 600 * 2];
        frame[0] = 0x1f; // one blue pixel, RGB565 little-endian
        b.lcd_frame(1024, 600, &frame);
        let (w, h, px, _) = b.display().unwrap();
        assert_eq!((w, h), (1024, 600));
        assert_ne!(px[0], 0);
    }
}
