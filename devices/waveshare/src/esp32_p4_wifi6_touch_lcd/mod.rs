//! Waveshare ESP32-P4-WIFI6-Touch-LCD-4B: an ESP32-P4 (v1.x silicon for the factory image, whose
//! bootloader accepts chip revisions 1.00-1.99) with 32 MB of flash and PSRAM, a 4" 720 × 720
//! ST7703 panel on MIPI-DSI, and an ESP32-C6 Wi-Fi co-processor on SDIO slot 1 whose enable the
//! P4 drives on GPIO 54 (ESP-Hosted's `ESP_HOSTED_SDIO_RESET_SLAVE_GPIO` for
//! `ESP_HOSTED_P4_DEV_BOARD_FUNC_BOARD` with a C6, which the factory project selects in its
//! `sdkconfig.defaults`). The co-processor runs the firmware given with `--coprocessor`, e.g. the
//! board's own `examples/factory/spiffs/c6/esp_hosted-3.0.10.bin`.
//! The GT911 touch sits on I2C (SDA 7, SCL 8) without its INT routed: the firmware polls it
//! (waveshare_boards ea1460dd, `boards/esp32_p4_wifi6_touch_lcd_4b/board_devices.yaml`).
//! The ES8311 (I2C 0x18) plays what I2S1 sends on GPIO 9 and the ES7210 (I2C 0x40) records onto
//! GPIO 11 (`board_peripherals.yaml`: I2S port 1, MCLK 13, BCLK 12, WS 10, DOUT 9, DIN 11). Not
//! modelled: the NS4150B amplifier's enable (GPIO 53); the backlight (LEDC on GPIO 26, not
//! modelled on the P4) is taken as on.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, Wiring};
use chips::display::{st7703::ST7703_720X720, Panel};
use chips::audio::{es7210::Es7210, es8311::{self, Es8311}};
use chips::touch::gt911::{self, Gt911, Gt911At, Variant};
use esp_soc::coproc::CoprocessorWiring;
use std::sync::OnceLock;

pub const PIN_BOOT: u8 = 35;
pub const PIN_C6_ENABLE: u8 = 54;
pub const PIN_I2C_SDA: u8 = 7;
pub const PIN_I2C_SCL: u8 = 8;
pub const PIN_I2S_DOUT: u8 = 9;
pub const PIN_I2S_DIN: u8 = 11;

pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

struct Lcd4bWiring;
impl Wiring for Lcd4bWiring {
    fn rails(&self, _: &Lines) -> Rails { Rails { powered: true, panel_power: true, backlight: 1.0, ..Rails::default() } }
    fn watched_pins(&self) -> u64 { 0 }
    fn load_ma(&self, _: &Rails) -> f64 { 250.0 }
}

pub fn board() -> Board {
    let panel = shared(Panel::new(ST7703_720X720));
    let touch = shared(Gt911::new(Variant::Gt911, 720, 720));
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(gt911::ADDRESS, &shared(Gt911At::new(&touch, gt911::ADDRESS)))
        .chip(gt911::ADDRESS_BACKUP, &shared(Gt911At::new(&touch, gt911::ADDRESS_BACKUP)));
    let (codec, adc) = (shared(Es8311::new()), shared(Es7210::new()));
    let i2c = i2c.chip(es8311::address(false), &codec).chip(0x40, &adc);
    Board::new(family().device("esp32-p4-wifi6-touch-lcd-4b"), Lcd4bWiring).with_display(&panel).with_touch(&touch, None, 720, 720)
        .with_i2c(i2c).with_key("boot", PIN_BOOT)
        .with_audio_chip_out(PIN_I2S_DOUT, &codec).with_audio_in(PIN_I2S_DIN, &adc)
        .with_coprocessor(CoprocessorWiring { soc: "esp32c6", enable_pin: PIN_C6_ENABLE, sdio_slot: 1, flash_mb: 4 })
        .ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("esp32-p4-wifi6-touch-lcd-4b"), build: board }] }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
    #[test]
    fn the_c6_hangs_on_slot_1() {
        use esp_soc::board::BoardModel;
        assert_eq!(board().coprocessor().map(|w| (w.soc, w.enable_pin, w.sdio_slot)), Some(("esp32c6", 54, 1)));
    }
}
