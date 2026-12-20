//! M5Stack CoreP4X: an M5Stamp-P4X (ESP32-P4 v3, 16 MB of flash, 32 MB of PSRAM) behind a 2.64"
//! 480 × 480 ST7102 on MIPI-DSI, with the system I2C bus (SDA 11, SCL 9; xiaozhi's
//! `boards/m5stack/corep4x/config.h`) carrying the M5PM1 power MCU (0x6E), the M5IOE1 expander
//! (0x4F), the CST3530 touch (0x1A, INT on GPIO 1), the ES8311 (0x18) and ES7210 (0x40), the
//! RX8130CE (0x32) and the LSM6DS3TR-C (0x6A). The expander switches the panel's power (IO10) and
//! reset (IO11), the touch reset (IO8), the codecs' power (IO1) and the AW8737A (IO3), and dims the
//! backlight with its first PWM channel (`M5IOE1_PWM_CH1`, duty at 1Bh) on IO9. I2S: MCLK 2, BCLK 6, WS 4, DOUT 3, DIN 5. The ESP32-C6
//! co-processor sits on SDIO slot 1 (pins 43..48) with its enable on GPIO 42 (`config.json`:
//! `CONFIG_ESP_HOSTED_SDIO_GPIO_RESET_SLAVE=42`, `..._RESET_ACTIVE_HIGH`: ESP-Hosted's name for a pin
//! that is the chip's enable, high to run).
//! Not modelled: the IR transmitter and receiver, the IP101 Ethernet PHY, the microSD slot.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, Shared, Wiring};
use chips::audio::aw8737a::{self, Aw8737a};
use chips::audio::es7210::Es7210;
use chips::audio::es8311::{self, Es8311};
use chips::display::{st7102::ST7102_480X480, Panel};
use chips::io_expander::m5ioe1::{self, M5ioe1};
use chips::io_expander::IoExpander;
use chips::motion::lsm6ds3tr_c::{self, Lsm6ds3trC};
use chips::power::m5pm1::{self, M5pm1};
use chips::rtc::rx8130ce::Rx8130ce;
use chips::touch::cst3530::{self, Cst3530};
use esp_soc::coproc::CoprocessorWiring;
use chips::storage::sdcard::SdCard;
use std::sync::OnceLock;

pub const PIN_TOUCH_INT: u8 = 1;
pub const PIN_I2S_OUT: u8 = 3;
pub const PIN_I2S_IN: u8 = 5;
pub const PIN_I2C_SCL: u8 = 9;
pub const PIN_I2C_SDA: u8 = 11;
pub const PIN_BOOT: u8 = 35;
pub const PIN_C6_ENABLE: u8 = 42;
/// The microSD socket in SPI mode: SCK G10, MOSI G7, MISO G8, CS G50 (M5Stack's CoreP4X pin map,
/// https://docs.m5stack.com/en/core/CoreP4X, and its microSD example,
/// https://docs.m5stack.com/en/arduino/corep4x/microsd: `SD.begin(50, SPI, 4000000)`). Its supply,
/// the 3V3_L3B rail that M5IOE1 PYG12 enables, is taken as on like the other expander lines
/// (`rails`); the card detect on PYG13 is not modelled.
pub const SD_PINS: board_kit::SdPins = board_kit::SdPins { clk: 10, cmd: 7, data: [8, board_kit::NC, board_kit::NC, 50] };

/// M5IOE1 pins (0-based: IO1 is 0). The panel's (IO10 power, IO11 reset, IO9 PWM channel 0) and
/// the touch reset (IO8) are not followed (`rails`).
const IOE_AUDIO_POWER: u8 = 0;
const IOE_PA: u8 = 2;

pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct CoreP4xWiring { ioe: Shared<M5ioe1>, amp: Shared<Aw8737a> }
impl Wiring for CoreP4xWiring {
    fn rails(&self, _: &Lines) -> Rails {
        let io = self.ioe.lock().unwrap();
        let on = |n| io.output(n) == Some(true);
        let audio = on(IOE_AUDIO_POWER);
        let pa = audio && on(IOE_PA);
        self.amp.lock().unwrap().set_ctrl(pa);
        // The P4 model does not advance the board between GPIO changes (crates/soc/esp32p4/README.md),
        // so what the expander drives is not followed in time: the panel is taken as supplied, out
        // of reset and lit, as on the other P4 boards.
        Rails { panel_power: true, panel_reset: false, touch_reset: false, backlight: 1.0, audio_in_power: audio, audio_out_power: audio,
                outputs: vec![("speaker", pa as u8 as f64)], ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 0 }
    fn load_ma(&self, r: &Rails) -> f64 { 180.0 + 120.0 * r.backlight }
}

pub fn board() -> Board {
    let (ioe, pm, imu, rtc) = (shared(M5ioe1::new()), shared(M5pm1::new()), shared(Lsm6ds3trC::new()), shared(Rx8130ce::new()));
    let (codec, adc, amp) = (shared(Es8311::new()), shared(Es7210::new()), shared(aw8737a::new()));
    let touch = shared(Cst3530::new(480, 480));
    let panel = shared(Panel::new(ST7102_480X480));
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(es8311::address(false), &codec).chip(0x40, &adc).chip(cst3530::ADDRESS, &touch)
        .chip(m5ioe1::ADDRESS, &ioe).chip(m5pm1::ADDRESS, &pm).chip(lsm6ds3tr_c::ADDRESS, &imu).chip(0x32, &rtc);
    Board::new(family().device("corep4x"), CoreP4xWiring { ioe, amp: amp.clone() })
        .with_display(&panel).with_touch(&touch, Some(PIN_TOUCH_INT), 480, 480)
        .with_imu(&imu).with_rtc(&rtc).with_key("boot", PIN_BOOT)
        // echo reference: the ES8311's DAC_P through R54, R56 2.2k, C68 470 nF, R58 10k / R60 20k,
        // C72 220 nF into AEC_P, R109 (0 Ω), MIC3P (CoreP4X_SCH_20261112 sheet 4 "AEC")
        .with_audio_in(PIN_I2S_IN, &adc).with_audio_chip_out_then(PIN_I2S_OUT, &codec, &amp).with_audio_reference(PIN_I2S_IN, PIN_I2S_OUT, chips::audio::es7210::MIC3)
        .with_i2c(i2c)
        .with_coprocessor(CoprocessorWiring { soc: "esp32c6", enable_pin: PIN_C6_ENABLE, sdio_slot: 1, flash_mb: 4 })
        .with_sd_card(SD_PINS, Some(SdCard::formatted(64)))
        .ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("corep4x"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
