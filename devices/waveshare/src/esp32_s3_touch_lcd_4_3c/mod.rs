//! Waveshare ESP32-S3-Touch-LCD-4.3C: an ESP32-S3-WROOM-1-N16R8 (16 MB flash, 8 MB octal PSRAM) in
//! a black case behind a 4.3" 800 × 480 IPS panel with an ST7262 on the SoC's RGB interface and a
//! GT911 touch panel, and on one I2C bus a CH32V003 running Waveshare's expander firmware (the
//! touch panel's reset, the backlight's enable and PWM, the amplifier's enable, the microSD card's
//! CS), an ES8311 codec with an NS4150B amplifier, an ES7210 and a PCF85063A; BOOT; isolated
//! digital inputs and outputs, a 7-36 V input.
//!
//! | GPIO | wired to                         | GPIO | wired to                           |
//! | ---- | -------------------------------- | ---- | ---------------------------------- |
//! | 8, 9 | I2C SDA, SCL (CH32V003 0x24, ES8311 0x18, ES7210 0x40, PCF85063A 0x51, GT911 0x5D / 0x14) | 4 | touch INT |
//! | 14, 38, 18, 17, 10 | RGB B3..B7         | 39, 0, 45, 48, 47, 21 | RGB G2..G7         |
//! | 1, 2, 42, 41, 40 | RGB R3..R7           | 3, 46, 5, 7 | RGB VSYNC, HSYNC, DE, PCLK  |
//! | 6, 44, 16 | I2S MCLK, BCLK, LRCK        | 15, 43 | I2S data to the ES8311, from the ES7210 |
//! | 12, 11, 13 | microSD CLK, CMD, D0 (SDMMC) | 0   | BOOT key (low = pressed)           |
//!
//! CH32V003 (0x24): EXIO1 the touch panel's reset, EXIO2 DISP (the backlight's enable), EXIO3 the
//! NS4150B's CTRL, EXIO4 the microSD card's D3; its PWM sets the backlight inverted (brightness =
//! 1 − duty), its ADC reads the battery.
//!
//! Pins from xiaozhi-esp32 v2.6.0 `main/boards/waveshare/esp32-s3-touch-lcd-4.3c` (config.h L31-58;
//! the `.cc` L88-99: EXIO1..3 set high, the touch panel's reset pulsed with INT held low, which
//! latches 0x5D) and Waveshare's BSP (`esp32_s3_touch_lcd_4_3c.c` L417-428: the inverted PWM;
//! EXIO3 the amplifier, as the schematic says; the wiki's table says EXIO4).
//!
//! Guesses (README, known discrepancies): the ST7262's strapping (no mirroring); the isolated
//! inputs and outputs, the battery and the microSD card (SDMMC) are not modelled.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, Shared, Wiring};
use chips::audio::es7210::Es7210;
use chips::audio::es8311::Es8311;
use chips::audio::ns4150b::Ns4150b;
use chips::display::dcs::Panel;
use chips::display::st7262::ST7262;
use chips::io_expander::ch32v003::{self, Ch32v003};
use chips::io_expander::IoExpander;
use chips::rtc::pcf85063a::Pcf85063a;
use chips::touch::gt911::{self, Gt911, Gt911At, Variant as TouchVariant};
use std::sync::OnceLock;

pub const PIN_BOOT: u8 = 0;
pub const PIN_TOUCH_INT: u8 = 4;
pub const PIN_I2C_SDA: u8 = 8;
pub const PIN_I2C_SCL: u8 = 9;
pub const PIN_I2S_OUT: u8 = 15;
pub const PIN_I2S_IN: u8 = 43;
/// CH32V003 pins
const IO_TOUCH_RESET: u8 = 1;
const IO_DISP: u8 = 2;
const IO_PA: u8 = 3;

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct Lcd43cWiring { io: Shared<Ch32v003>, pa: Shared<Ns4150b> }
impl Wiring for Lcd43cWiring {
    fn rails(&self, _: &Lines) -> Rails {
        let io = self.io.lock().unwrap();
        let pa = io.output(IO_PA) == Some(true);
        self.pa.lock().unwrap().set_ctrl(pa);
        let backlight = if io.output(IO_DISP) == Some(true) { 1.0 - io.duty() } else { 0.0 };
        Rails { touch_reset: io.output(IO_TOUCH_RESET) == Some(false), backlight, outputs: vec![("speaker", pa as u8 as f64)], ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 0 }
    fn load_ma(&self, r: &Rails) -> f64 { 200.0 + 250.0 * r.backlight }
}

pub fn board() -> Board {
    let (io, codec, adc, pa, rtc) = (shared(Ch32v003::new()), shared(Es8311::new()), shared(Es7210::new()), shared(Ns4150b::new()), shared(Pcf85063a::new()));
    let (panel, touch) = (shared(Panel::new(ST7262)), shared(Gt911::new(TouchVariant::Gt911, 800, 480)));
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(ch32v003::ADDRESS, &io).chip(chips::audio::es8311::address(false), &codec)
        .chip(0x40, &adc).chip(0x51, &rtc)
        .chip(gt911::ADDRESS, &shared(Gt911At::new(&touch, gt911::ADDRESS))).chip(gt911::ADDRESS_BACKUP, &shared(Gt911At::new(&touch, gt911::ADDRESS_BACKUP)));
    Board::new(family().device("esp32-s3-touch-lcd-4.3c"), Lcd43cWiring { io: io.clone(), pa: pa.clone() })
        .with_display(&panel).with_touch(&touch, Some(PIN_TOUCH_INT), 800, 480).with_rtc(&rtc)
        .with_key("boot", PIN_BOOT)
        // echo reference: the ES8311's OUTP into ADC_MIC3_P through the AEC divider (2.2k, 470 nF,
        // 10k/20k, 220 nF), ESP32-S3-Touch-LCD-4.3C schematic, block "AEC"
        .with_audio_in(PIN_I2S_IN, &adc).with_audio_chip_out_then(PIN_I2S_OUT, &codec, &pa).with_audio_reference(PIN_I2S_IN, PIN_I2S_OUT, chips::audio::es7210::MIC3)
        .with_i2c(i2c).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("esp32-s3-touch-lcd-4.3c"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
