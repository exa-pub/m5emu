//! Espressif ESP32-S3-BOX (the first BOX, discontinued): an ESP32-S3-WROOM-1-N16R8, a 320 × 240
//! ILI9342C on SPI, a TT21100 touch panel with the home key, an ES8311 codec with an NS4150
//! amplifier, an ES7210 ADC with two analog microphones, an ICM-42607-P and the mute flip-flop
//! of the BOX-3, whose wiring it shares (`esp32_s3_box_3::BoxWiring`).
//!
//! Pins from esp-bsp `bsp/esp-box/include/bsp/esp-box.h` L67-L110 (pinned in the README) and the
//! xiaozhi board `esp32-s3-box/config.h`: as on the BOX-3 but for the backlight on GPIO45 and
//! LRCK on GPIO47; the LCD reset on GPIO48 is active low here (esp-bsp's panel config has no
//! `reset_active_high`, esp-box.c L298-L302; xiaozhi sets it 0), shared with the touch panel.
//! The TT21100's x axis runs against the picture's (esp-bsp `mirror_x = 1`, esp-box.c L380).
//! The ICM-42607-P is on the V2.5 BOM.
use crate::esp32_s3_box_3::{self as box3, BoxWiring};
use board_kit::{TouchMount, shared, Board, Device, Family, I2cBus, SpiBus};
use chips::motion::icm_42607_p::Icm42607;
use chips::touch::tt21100::{self, Tt21100};
use std::sync::OnceLock;

pub const PIN_BACKLIGHT: u8 = 45;

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

pub fn board() -> Board {
    let (imu, touch) = (shared(Icm42607::new()), shared(Tt21100::new()));
    let (i2c, codec, adc, amp) = box3::audio(I2cBus::new(box3::PIN_I2C_SDA, box3::PIN_I2C_SCL).chip(0x68, &imu).chip(tt21100::ADDRESS, &touch));
    // the echo reference: DAC_AOUTLP into MIC3P through R52 (0 Ω), SCH_ESP32-S3-BOX_V2.5 sheet "AEC"
    adc.lock().unwrap().set_reference_inputs(1 << 2);
    let spi = SpiBus::new(box3::PIN_SCLK, box3::PIN_MOSI, None).panel(box3::PANEL, box3::PIN_LCD_CS, box3::PIN_LCD_DC);
    Board::new(family().device("esp32-s3-box"), BoxWiring { amp: amp.clone(), muted: false, reset_pin: box3::PIN_LCD_RESET, reset_active_high: false, backlight_pin: PIN_BACKLIGHT })
        .with_imu(&imu).with_touch(&touch, Some(box3::PIN_TOUCH_INT), 320, 240).touch_mounted(TouchMount { mirror_x: true, ..TouchMount::default() })
        .with_key("boot", box3::PIN_BOOT).with_touch_key("home", 0)
        .with_audio_in(box3::PIN_I2S_IN, &adc).with_audio_chip_out_then(box3::PIN_I2S_OUT, &codec, &amp).with_audio_reference(box3::PIN_I2S_IN, box3::PIN_I2S_OUT)
        .with_i2c(i2c).with_spi(spi).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("esp32-s3-box"), build: board }] }

#[cfg(test)]
mod tests {
    use super::*;
    use esp_soc::board::BoardModel;

    #[test]
    fn the_reset_is_active_low_and_touch_x_is_mirrored() {
        let mut b = board();
        assert!(!b.rails.panel_reset, "undriven: out of reset");
        b.gpio_output_at(0, &[(box3::PIN_LCD_RESET, false)], 1 << box3::PIN_LCD_RESET, 0);
        assert!(b.rails.panel_reset && b.rails.touch_reset);
        b.gpio_output_at(0, &[(box3::PIN_LCD_RESET, true)], 1 << box3::PIN_LCD_RESET, 1 << box3::PIN_LCD_RESET);
        b.touch(10, 20, true);
        assert!(b.host_state().contains("\"touch\":[{\"id\":0,\"x\":10,\"y\":20}]"), "the page sees its own point");
    }

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
