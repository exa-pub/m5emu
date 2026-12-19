//! LILYGO T-Display-P4 (TFT version): an ESP32-P4 (v1.x silicon for the images LILYGO publishes,
//! which accept chip revisions up to 1.99) with 16 MB of flash and 32 MB of PSRAM, the 4.05"
//! 540 × 1168 HI8561 on MIPI-DSI, and two I2C buses (xiaozhi's `boards/lilygo/t-display-p4`,
//! `t_display_p4_config.h`): on SDA 7 / SCL 8 the XL9535 expander (0x20) that switches the 3.3 V
//! and 5 V rails, the screen's reset (IO2), the touch reset (IO3) and the ESP32-C6's enable (IO14),
//! with the PCF8563 (0x51) and the BQ27220 (0x55); on SDA 20 / SCL 21 the ES8311 (0x18; I2S MCLK
//! 13, BCLK 12, WS 9, DOUT 10, DIN 11). Not modelled: the HI8561's touch half (I2C 0x68), the
//! backlight's PWM (GPIO 51; taken as on), the ICM-20948, the AW86224 haptics, the SX1262, the GPS,
//! the camera, and the ESP32-C6, whose enable is an expander line and not a SoC pin.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, Wiring};
use chips::audio::es8311::{self, Es8311};
use chips::display::{hi8561::HI8561_540X1168, Panel};
use chips::rtc::pcf8563::Pcf8563;
use chips::storage::sdcard::SdCard;
use std::sync::OnceLock;

pub const PIN_I2C1_SDA: u8 = 7;
pub const PIN_I2C1_SCL: u8 = 8;
pub const PIN_I2S_OUT: u8 = 10;
pub const PIN_I2S_IN: u8 = 11;
pub const PIN_I2C2_SDA: u8 = 20;
pub const PIN_I2C2_SCL: u8 = 21;
pub const PIN_BOOT: u8 = 35;
/// The microSD socket on SD slot 0's IO MUX pins, four data lines: CLK 43, CMD 44, D0..D3 39..42
/// (lilygo_device_driver a47cf73e, `src/device/t_display_p4/t_display_p4_config.h` L141-170;
/// xiaozhi 8b51b123 `t_display_p4_config.h` L100-127). Its supply is the XL9535's IO15, active low
/// (`kSdPowerEn`, config.h L49; driver.cpp L1568-1571), taken as on like the expander's other lines.
pub const SD_PINS: board_kit::SdPins = board_kit::SdPins { clk: 43, cmd: 44, data: [39, 40, 41, 42] };

pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

/// The P4 model does not follow an expander's lines in time (crates/soc/esp32p4/README.md): the
/// rails the XL9535 switches and the screen's reset are taken as on.
#[derive(emu_snap::Snap)]
struct TDisplayP4Wiring;
impl Wiring for TDisplayP4Wiring {
    fn rails(&self, _: &Lines) -> Rails { Rails { powered: true, panel_power: true, backlight: 1.0, ..Rails::default() } }
    fn watched_pins(&self) -> u64 { 0 }
    fn load_ma(&self, _: &Rails) -> f64 { 300.0 }
}

pub fn board() -> Board {
    let panel = shared(Panel::new(HI8561_540X1168));
    let (expander, rtc, codec) = (shared(chips::io_expander::xl9535::new()), shared(Pcf8563::new()), shared(Es8311::new()));
    // a 1500 mAh cell at 80 % (a guess: no battery is specified)
    let gauge = shared(chips::power::bq27220::Bq27220::new(chips::power::Cell::new(1500.0, 0.8)));
    let i2c1 = I2cBus::new(PIN_I2C1_SDA, PIN_I2C1_SCL).chip(0x20, &expander).chip(0x51, &rtc).chip(0x55, &gauge);
    let i2c2 = I2cBus::new(PIN_I2C2_SDA, PIN_I2C2_SCL).chip(es8311::address(false), &codec);
    Board::new(family().device("t-display-p4"), TDisplayP4Wiring)
        .with_display(&panel).with_rtc(&rtc).with_key("boot", PIN_BOOT)
        .with_audio_chip_out(PIN_I2S_OUT, &codec).with_audio_chip_in(PIN_I2S_IN, &codec)
        .with_i2c(i2c1).with_i2c(i2c2)
        .with_sd_card(SD_PINS, Some(SdCard::formatted(64)))
        .ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("t-display-p4"), build: board }] }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
