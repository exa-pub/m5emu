//! Spotpear ESP32-S3 3.5" LCD "TV" (ESP32S3-MAX35-TV): an ESP32-S3R8 with 16 MB of flash in a
//! mini TV box, a 3.5" 480 × 320 ST7796S panel (mounted landscape) on SPI, a microSD slot, a
//! GT911 capacitive touch panel, an ES8311 codec driving an NS4150B speaker amplifier, an ES7210
//! with two microphones, a DVP camera (OV5640 in the 5 MP SKU), and the BOOT key.
//!
//! | GPIO | wired to                     | GPIO | wired to                              |
//! | ---- | ---------------------------- | ---- | ------------------------------------- |
//! | 46   | SPI SCLK (LCD, microSD)      | 15, 14 | I2C SDA, SCL (codecs, touch, camera SCCB) |
//! | 48   | SPI MOSI                     | 16, 9, 45 | I2S MCLK, SCLK, LRCK               |
//! | 21   | microSD MISO                 | 8    | I2S data out, to the ES8311           |
//! | 5, 47 | LCD CS, D/C                 | 10   | I2S data in, from the ES7210          |
//! | 13   | microSD CS                   | 43   | NS4150B CTRL (shares U0TXD through a 0R option) |
//! | 42   | backlight, through a P-MOSFET (low = lit) | 6 | battery voltage (ADC)       |
//! | 0    | BOOT key                     | 41, 39, 40, 38 | camera XCLK, VSYNC, HREF, PCLK |
//! | 12, 4, 11, 17, 18, 3, 1, 2 | camera D0..D7 |  |                                    |
//!
//! Sources: Spotpear's schematic `ESP32S3-3.5inch-AI-1.pdf` (its net names: LCD_CS GP5, LCD_DC
//! GP47, WR/SCL GP46, SPI/SDA GP48, PWM_BL GP42 into an APM2307, PA_CTRL GP43, SD_CS GP13,
//! SD_MISO GP21, VBAT_ADC GP6, IIS_* GP16/9/45/8/10, the camera's D0..D7) and RealDeco's
//! ESPHome `spotpear-tv_hw.yaml`, which matches it. The panel's and the camera's reset lines are
//! RC / pull-ups, not SoC pins; the touch panel's INT and RST reach only its connector (INT with
//! the pull-up R25), so nothing on the SoC side selects the GT911's address; the camera's PWDN is
//! pulled low. The power key
//! goes to a SAM8108 load switch, not to the SoC.
//!
//! The factory firmware drives the microSD through the SDMMC host (the SoC's SD host is a stub
//! with an empty slot), so no card is modelled; its SPI-mode wiring (SD_CS GP13, SD_MISO GP21,
//! SCLK and MOSI through 0R options) is not put on the bus either.
//!
//! Guesses (in the README's discrepancies): the camera fitted is the OV5640 of the 5 MP SKU (the
//! factory firmware probes only a 16-bit-register sensor and resets the board without one); the
//! ES7210 sits at 0x40 and the ES8311 at 0x18 (the drivers' defaults); the
//! WS2812B's data pin is not known and the LED is not modelled; the GT911 is taken to answer at
//! 0x5D (the factory firmware probes 0x5D and 0x14 but then drives the default address, so the
//! board must come up at 0x5D, although INT is pulled up while its RC reset ends).
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, SpiBus, Wiring};
use chips::audio::es7210::Es7210;
use chips::audio::es8311::Es8311;
use chips::camera::ov5640::{Ov5640, Variant as CameraVariant};
use chips::display::st7796::ST7796;
use chips::display::PanelSpec;
use chips::touch::gt911::{Gt911, Gt911At, Variant as TouchVariant};
use std::sync::OnceLock;

pub const PIN_BOOT: u8 = 0;
pub const PIN_LCD_CS: u8 = 5;
pub const PIN_I2S_OUT: u8 = 8;
pub const PIN_I2S_IN: u8 = 10;
pub const PIN_SD_CS: u8 = 13;
pub const PIN_I2C_SCL: u8 = 14;
pub const PIN_I2C_SDA: u8 = 15;
pub const PIN_SD_MISO: u8 = 21;
pub const PIN_BACKLIGHT: u8 = 42;
pub const PIN_PA: u8 = 43;
pub const PIN_SCLK: u8 = 46;
pub const PIN_LCD_DC: u8 = 47;
pub const PIN_MOSI: u8 = 48;

/// The 3.5" IPS glass, landscape in the case, in front of the portrait ST7796S: the factory
/// firmware (MADCTL E8h, MX | MY | MV, colours inverted as for IPS; ESPHome's mipi_spi with
/// swap_xy, mirror_x, mirror_y and invert_colors) draws upright on it when the glass shows RAM
/// row 479 at its left and column 319 at its top.
pub const ST7796S_TV: PanelSpec = PanelSpec { name: "ST7796", ips: true, swap_xy: true, upside_down: true, ..ST7796 };

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct TvWiring;
impl Wiring for TvWiring {
    /// USB or the battery (through the MP2636 and the power switch) supplies the board. GPIO 42
    /// drives the gate of the backlight's P-MOSFET; GPIO 43 the NS4150B's CTRL.
    fn rails(&self, lines: &Lines) -> Rails {
        Rails { backlight: 1.0 - lines.average(PIN_BACKLIGHT, 1.0), audio_out_power: lines.driven(PIN_PA) == Some(true), ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_BACKLIGHT | 1 << PIN_PA }
    fn load_ma(&self, r: &Rails) -> f64 { 140.0 + 120.0 * r.backlight }
}

pub fn board() -> Board {
    let (dac, adc, camera) = (shared(Es8311::new()), shared(Es7210::new()), shared(Ov5640::new(CameraVariant::Ov5640)));
    // the GT911 comes up at 0x5D: the factory firmware probes both addresses but drives the
    // controller at the default one
    let gt = shared(Gt911::new(TouchVariant::Gt911, 480, 320));
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(0x18, &dac).chip(0x40, &adc).chip(0x3c, &camera)
        .chip(0x5d, &shared(Gt911At::new(&gt, 0x5d))).chip(0x14, &shared(Gt911At::new(&gt, 0x14)));
    let spi = SpiBus::new(PIN_SCLK, PIN_MOSI, None).panel(ST7796S_TV, PIN_LCD_CS, PIN_LCD_DC);
    Board::new(family().device("spotpear-tv"), TvWiring)
        .with_touch(&gt, None, 480, 320)
        .with_key("boot", PIN_BOOT)
        // echo reference: the ES8311's OUTP through R44 (2.2k) and the AEC divider, C106 (0.22 µF) into
        // ADC3_MICP, the ES7210's MIC3P (ESP32S3-3.5inch schematic)
        .with_audio_chip_out(PIN_I2S_OUT, &dac).with_audio_in(PIN_I2S_IN, &adc).with_audio_reference(PIN_I2S_IN, PIN_I2S_OUT, chips::audio::es7210::MIC3)
        .with_camera(&camera, None, None)
        .with_i2c(i2c).with_spi(spi).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("spotpear-tv"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;
    use esp_soc::board::BoardModel;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }

    #[test]
    fn the_backlight_is_lit_by_a_low_gate_and_the_amplifier_by_gpio43() {
        let mut lines = Lines::default();
        lines.out_enable = 1 << PIN_BACKLIGHT | 1 << PIN_PA;
        let r = TvWiring.rails(&lines);
        assert_eq!(r.backlight, 1.0);
        assert!(!r.audio_out_power);
        lines.out_level = 1 << PIN_BACKLIGHT | 1 << PIN_PA;
        let r = TvWiring.rails(&lines);
        assert_eq!(r.backlight, 0.0);
        assert!(r.audio_out_power);
    }

    #[test]
    fn the_gt911_answers_at_0x5d() {
        let mut b = board();
        let mut at = |addr: u8| { let mut d = b.i2c_devices().into_iter().find(|(bus, a, _)| *bus == 0 && *a == addr).unwrap().2; let ok = d.start(false); d.stop(); ok };
        assert!(at(0x5d));
        assert!(!at(0x14));
    }
}
