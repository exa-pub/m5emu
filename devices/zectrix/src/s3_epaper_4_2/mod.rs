//! Zectrix Note 4 (S3 ePaper 4.2): an ESP32-S3 (16 MB flash, octal PSRAM) behind a 4.2" 400 × 300
//! e-paper on an SSD2683, an ES8311 codec with an amplifier, a PCF8563, an NFC tag, three keys and
//! a Li-ion cell on a latch.
//!
//! | GPIO | wired to                        | GPIO | wired to                            |
//! | ---- | ------------------------------- | ---- | ----------------------------------- |
//! | 12, 13 | e-paper SCK, SDA (3-wire reads back on it) | 47, 48 | I2C SDA, SCL (ES8311, PCF8563 0x51, NFC 0x55) |
//! | 11, 10 | e-paper CS, D/C               | 14, 38, 15 | I2S MCLK, WS, BCLK               |
//! | 9, 8 | e-paper reset, BUSY (low = busy) | 16, 45 | I2S DIN (from the codec), DOUT    |
//! | 6    | e-paper supply (high = on)      | 42, 46 | audio supply, amplifier enable (high = on) |
//! | 0, 39, 18 | OK, UP, DOWN keys          | 17   | power latch                         |
//! | 2, 1 | charging (low), charge full     | 5, 7, 21 | RTC INT, NFC field detect, NFC supply |
//! | 3    | power LED (low = lit)           | 4    | battery (ADC1_CH3, half the cell)   |
//!
//! Pins from Zectrix's reference demo (`zectrix_board_config.h`, `zectrix_epd.h`; itopinion/
//! zectrix-note4-epd-demo at ca285c98) and xiaozhi's `boards/zectrix/zectrix-s3-epaper-4.2/
//! config.h`, which agree; the battery from xiaozhi's board code (`BatteryGetVoltage`: ADC1
//! channel 3 at 12 dB, the reading doubled).
//!
//! Not modelled: the GT23SC6699 NFC tag (it does not answer at 0x55), the latch and the charger
//! (the cell is `board_kit::Battery`).
//! Guesses (in the README's discrepancies): the board sits on USB, charging (GPIO 2 low, 1 high).
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, SpiBus, Wiring};
use chips::audio::es8311::Es8311;
use chips::display::ssd2683::SSD2683_400X300;
use chips::display::PanelSpec;
use chips::rtc::pcf8563::Pcf8563;
use std::sync::OnceLock;

pub const PIN_KEY_OK: u8 = 0;
pub const PIN_CHARGE_FULL: u8 = 1;
pub const PIN_CHARGING: u8 = 2;
pub const PIN_LED: u8 = 3;
pub const PIN_BATTERY: u8 = 4;
pub const PIN_EPD_POWER: u8 = 6;
pub const PIN_EPD_BUSY: u8 = 8;
pub const PIN_EPD_RST: u8 = 9;
pub const PIN_EPD_DC: u8 = 10;
pub const PIN_EPD_CS: u8 = 11;
pub const PIN_EPD_SCK: u8 = 12;
pub const PIN_EPD_SDA: u8 = 13;
pub const PIN_I2S_DIN: u8 = 16;
pub const PIN_KEY_DOWN: u8 = 18;
pub const PIN_KEY_UP: u8 = 39;
pub const PIN_AUDIO_POWER: u8 = 42;
pub const PIN_I2S_DOUT: u8 = 45;
pub const PIN_PA: u8 = 46;
pub const PIN_I2C_SDA: u8 = 47;
pub const PIN_I2C_SCL: u8 = 48;

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct NoteWiring;
impl Wiring for NoteWiring {
    /// GPIO 6 supplies the e-paper, GPIO 9 resets it; GPIO 42 the audio and 46 the amplifier.
    fn rails(&self, lines: &Lines) -> Rails {
        let on = |p: u8| lines.driven(p) == Some(true);
        Rails { panel_power: on(PIN_EPD_POWER), panel_reset: lines.driven(PIN_EPD_RST) == Some(false), backlight: 1.0,
                audio_out_power: on(PIN_AUDIO_POWER) && on(PIN_PA), audio_in_power: on(PIN_AUDIO_POWER),
                // the power LED lights with its pin low (zectrix_board.cc `SetPowerLed`: `on ? 0 : 1`)
                outputs: vec![("led", (lines.driven(PIN_LED) == Some(false)) as u8 as f64)], ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { [PIN_EPD_POWER, PIN_EPD_RST, PIN_AUDIO_POWER, PIN_PA, PIN_LED].iter().fold(0, |m, &p| m | 1 << p) }
    fn load_ma(&self, _: &Rails) -> f64 { 60.0 }
    /// Guess: on USB the charger says charging (GPIO 2 low), not full.
    fn inputs(&self, _: &Rails, _: Option<&PanelSpec>) -> Vec<(u8, bool)> { vec![(PIN_CHARGING, false), (PIN_CHARGE_FULL, true)] }
}

pub fn board() -> Board {
    let codec = shared(Es8311::new());
    let rtc = shared(Pcf8563::new());
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(0x18, &codec).chip(0x51, &rtc);
    // 3-wire SPI: the controller answers 40h on the same data line (zectrix_epd.cc ReadData)
    let spi = SpiBus::new(PIN_EPD_SCK, PIN_EPD_SDA, None).panel_with_busy(SSD2683_400X300, PIN_EPD_CS, PIN_EPD_DC, PIN_EPD_BUSY);
    Board::new(family().device("zectrix-note4"), NoteWiring)
        .with_key("ok", PIN_KEY_OK).with_key("up", PIN_KEY_UP).with_key("down", PIN_KEY_DOWN)
        .with_rtc(&rtc).with_battery_divider(PIN_BATTERY, 0.5)
        .with_audio_chip_out(PIN_I2S_DOUT, &codec).with_audio_chip_in(PIN_I2S_DIN, &codec)
        .with_i2c(i2c).with_spi(spi).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("zectrix-note4"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;
    use esp_soc::board::BoardModel;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }

    #[test]
    fn the_epaper_is_supplied_by_gpio6() {
        let mut b = board();
        assert!(!b.rails.panel_power);
        b.gpio_output_at(0, &[], 1 << PIN_EPD_POWER, 1 << PIN_EPD_POWER);
        assert!(b.rails.panel_power);
        assert_eq!(b.panel().unwrap().spec().name, "SSD2683");
    }
}
