//! The OEM 1.83" 2-mic box (Assistant Core 1.83" 2-Mic, the Vietnam fork's "xiaozhi-ai-iot-vietnam-1st",
//! RealDeco's Xingzhi Cube 1.83 2-mic): an ESP32-S3 N16R8, a 1.83" 284 × 240 TFT on an NV3030B
//! (SPI), an ES8311 codec into an NS4150 amplifier, an ES7210 with two microphones, BOOT and two
//! volume keys, a LiPo cell on a divider.
//!
//! | GPIO | wired to                      | GPIO | wired to                            |
//! | ---- | ----------------------------- | ---- | ----------------------------------- |
//! | 12, 11 | I2C SDA, SCL (ES8311 0x18, ES7210 0x40) | 5, 15, 16 | I2S MCLK, BCLK, LRCK  |
//! | 9, 10 | LCD SCLK, MOSI               | 6, 7 | I2S data to the ES8311, from the ES7210 |
//! | 14, 8 | LCD CS, D/C                  | 18, 13 | LCD reset, backlight (PWM, high = lit) |
//! | 4    | NS4150 CTRL                   | 17   | battery (ADC2_CH6, 100k/100k)       |
//! | 0    | BOOT key                      | 39, 40 | volume up, down keys              |
//! | 47   | charge detect (low = charging) | 21  | power latch (held high while on)    |
//!
//! Pins from the Assistant Core fork's `main/boards/assistantcore-1.83-2mic/config.h` and
//! `assistantcore_board.cc` (the NV3030B driven with esp_lcd's ST7789 driver and the board's own
//! table; X and Y swapped, Y mirrored, gap 36; the battery monitor on ADC2 channel 6 through
//! 100k/100k), which name the parts; the same pin map is in RealDeco's ESPHome YAML and the
//! Vietnam fork's `xiaozhi-ai-iot-vietnam-1st`.
//!
//! Not modelled: the power latch (the box stays on), the charger. Guesses (in the README's
//! discrepancies): the glass's mounting is what xiaozhi's swap and mirror imply; the charge-detect
//! line is left to the SoC's pull-up (not charging).
use board_kit::{shared, Board, Device, DeviceInfo, Family, I2cBus, Lines, Rails, Shared, SpiBus, Wiring};
use chips::audio::es7210::Es7210;
use chips::audio::es8311::Es8311;
use chips::audio::ns4150b::Ns4150b;
use chips::display::nv3030b::NV3030B;
use chips::display::PanelSpec;
use std::sync::OnceLock;

pub const PIN_BOOT: u8 = 0;
pub const PIN_PA: u8 = 4;
pub const PIN_MCLK: u8 = 5;
pub const PIN_I2S_OUT: u8 = 6;
pub const PIN_I2S_IN: u8 = 7;
pub const PIN_LCD_DC: u8 = 8;
pub const PIN_LCD_SCLK: u8 = 9;
pub const PIN_LCD_MOSI: u8 = 10;
pub const PIN_I2C_SCL: u8 = 11;
pub const PIN_I2C_SDA: u8 = 12;
pub const PIN_BACKLIGHT: u8 = 13;
pub const PIN_LCD_CS: u8 = 14;
pub const PIN_BATTERY: u8 = 17;
pub const PIN_LCD_RST: u8 = 18;
pub const PIN_KEY_39: u8 = 39;
pub const PIN_KEY_40: u8 = 40;

/// The 1.83" glass: 284 rows of the NV3030B's 240 × 320 RAM from row 36, mounted landscape with its
/// source lines the other way (what xiaozhi's swap with MY alone puts upright), normally black
/// (the board's table ends with INVON).
pub const NV3030B_1_83: PanelSpec = PanelSpec { swap_xy: true, cols_reversed: true, ips: true, ..NV3030B.glass("NV3030B-284x240", 240, 284, 0, 36) };

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

/// The backlight, the panel's reset and the amplifier's CTRL are SoC pins.
#[derive(emu_snap::Snap)]
pub(crate) struct BoxWiring { pub amp: Shared<Ns4150b> }
impl Wiring for BoxWiring {
    fn rails(&self, lines: &Lines) -> Rails {
        let pa = lines.driven(PIN_PA) == Some(true);
        self.amp.lock().unwrap().set_ctrl(pa);
        Rails { backlight: lines.average(PIN_BACKLIGHT, 0.0), panel_reset: lines.driven(PIN_LCD_RST) == Some(false),
                outputs: vec![("speaker", pa as u8 as f64)], ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_PA | 1 << PIN_BACKLIGHT | 1 << PIN_LCD_RST }
    fn load_ma(&self, r: &Rails) -> f64 { 120.0 + 60.0 * r.backlight }
}

/// The parts both boxes share, on their pins (`info`: the box's description): the codecs, the amplifier, the panel, the keys
/// (`up`, `down`: the pins of the volume keys), the battery's divider.
pub(crate) fn assemble(info: &'static DeviceInfo, panel: PanelSpec, up: u8, down: u8, i2c: impl FnOnce(I2cBus) -> I2cBus) -> Board {
    let (codec, adc, amp) = (shared(Es8311::new()), shared(Es7210::new()), shared(Ns4150b::new()));
    let bus = i2c(I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(0x18, &codec).chip(0x40, &adc));
    let spi = SpiBus::new(PIN_LCD_SCLK, PIN_LCD_MOSI, None).panel(panel, PIN_LCD_CS, PIN_LCD_DC);
    Board::new(info, BoxWiring { amp: amp.clone() })
        .with_key("boot", PIN_BOOT).with_key("vol+", up).with_key("vol-", down)
        .with_battery_divider(PIN_BATTERY, 0.5)
        // echo reference: xiaozhi's assistantcore-1.83-2mic/config.h (assistant-core fork; the 2.0"
        // box shares it) sets AUDIO_INPUT_REFERENCE (BoxAudioCodec takes the reference from TDM
        // slot 1, the ES7210's MIC3); no schematic is published: unverified
        .with_audio_in(PIN_I2S_IN, &adc).with_audio_chip_out_then(PIN_I2S_OUT, &codec, &amp).with_audio_reference(PIN_I2S_IN, PIN_I2S_OUT, chips::audio::es7210::MIC3)
        .with_i2c(bus).with_spi(spi)
}

pub fn board() -> Board { assemble(family().device("assistantcore-1.83-2mic"), NV3030B_1_83, PIN_KEY_39, PIN_KEY_40, |b| b).ready() }

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("assistantcore-1.83-2mic"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
