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
//!
//! The other sizes are the same board around another panel (Waveshare's BSPs
//! `esp32_p4_wifi6_touch_lcd_x` and `_xc`: the same I2C, I2S and C6 pins, GT911 touch): the 3.4C
//! (800 × 800) and 4C (720 × 720) round panels and the 8" and 10.1" (800 × 1280) on a JD9365, the
//! 7" (720 × 1280) on an ILI9881C; the 4.3" (480 × 800) on an ST7701S, the 5" (720 × 1280) on an
//! HX8394 and the 7B (1024 × 600) on an EK79007 (xiaozhi's `esp32-p4-wifi6-touch-lcd/config.h`). Their factory images carry the ESP-Hosted 1.x host; their C6 runs
//! an ESP-Hosted 1.4.7 slave built from source (`scripts/esp-hosted/build.sh`).
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, SdPins, Wiring};
use chips::storage::sdcard::SdCard;
use chips::display::{ek79007::EK79007, hx8394::HX8394_720X1280, ili9881c::ILI9881C_720X1280, jd9365, st7701s::ST7701S_DSI_480X800, st7703::ST7703_720X720, waveshare_dsi_mcu, Panel, PanelSpec};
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

#[derive(emu_snap::Snap)]
struct Lcd4bWiring;
impl Wiring for Lcd4bWiring {
    fn rails(&self, _: &Lines) -> Rails { Rails { powered: true, panel_power: true, backlight: 1.0, ..Rails::default() } }
    fn watched_pins(&self) -> u64 { 0 }
    fn load_ma(&self, _: &Rails) -> f64 { 250.0 }
}

/// The microSD socket on SD slot 0's IO MUX pins, four data lines: CLK 43, CMD 44, D0..D3 39..42,
/// no card detect, in every BSP of these boards (Waveshare-ESP32-components f4968653,
/// `bsp/esp32_p4_wifi6_touch_lcd_4b/include/bsp/esp32_p4_wifi6_touch_lcd_4b.h` L53-58, `_xc.h`,
/// `_x.h`, `_4_3.h`, `_5.h` L52-57 / L50-55, `_7b.h` L64-69; `esp32_p4_nano.h` L52-57). Its supply
/// is on unless firmware switches it off (an AO3401 whose gate GPIO 45 a 10K resistor holds low,
/// the 4B's and the Nano's schematics), which no BSP does: the card is taken as powered.
pub const SD_PINS: SdPins = SdPins { clk: 43, cmd: 44, data: [39, 40, 41, 42] };

pub fn board() -> Board { build("esp32-p4-wifi6-touch-lcd-4b", ST7703_720X720, 720, 720) }
pub fn board_3_4c() -> Board { build("esp32-p4-wifi6-touch-lcd-3.4c", jd9365::JD9365_800X800, 800, 800) }
pub fn board_4c() -> Board { build("esp32-p4-wifi6-touch-lcd-4c", jd9365::JD9365_720X720, 720, 720) }
pub fn board_7() -> Board { build("esp32-p4-wifi6-touch-lcd-7", ILI9881C_720X1280, 720, 1280) }
pub fn board_8() -> Board { build("esp32-p4-wifi6-touch-lcd-8", jd9365::JD9365_800X1280, 800, 1280) }
pub fn board_10_1() -> Board { build("esp32-p4-wifi6-touch-lcd-10.1", jd9365::JD9365_800X1280, 800, 1280) }
pub fn board_4_3() -> Board { build("esp32-p4-wifi6-touch-lcd-4.3", ST7701S_DSI_480X800, 480, 800) }
pub fn board_5() -> Board { build("esp32-p4-wifi6-touch-lcd-5", HX8394_720X1280, 720, 1280) }
pub fn board_7b() -> Board { build("esp32-p4-wifi6-touch-lcd-7b", EK79007, 1024, 600) }

fn build(id: &str, spec: PanelSpec, w: u16, h: u16) -> Board { assemble(family().device(id), spec, w, h, true, false) }

/// The board of this family and of the boards built around the same P4 core (the 86 Panel, the
/// Nano with a DSI display): `es7210` where the ES7210 microphone ADC is fitted, `dsi_mcu` where the
/// display board carries Waveshare's backlight microcontroller (its brightness is not followed: the
/// backlight is taken as on).
pub(crate) fn assemble(info: &'static board_kit::DeviceInfo, spec: PanelSpec, w: u16, h: u16, es7210: bool, dsi_mcu: bool) -> Board {
    let panel = shared(Panel::new(spec));
    let touch = shared(Gt911::new(Variant::Gt911, w, h));
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(gt911::ADDRESS, &shared(Gt911At::new(&touch, gt911::ADDRESS)))
        .chip(gt911::ADDRESS_BACKUP, &shared(Gt911At::new(&touch, gt911::ADDRESS_BACKUP)));
    let codec = shared(Es8311::new());
    let i2c = i2c.chip(es8311::address(false), &codec);
    let i2c = if dsi_mcu { i2c.chip(waveshare_dsi_mcu::ADDRESS, &shared(waveshare_dsi_mcu::WaveshareDsiMcu::new())) } else { i2c };
    let (i2c, adc) = if es7210 { let adc = shared(Es7210::new()); (i2c.chip(0x40, &adc), Some(adc)) } else { (i2c, None) };
    let b = Board::new(info, Lcd4bWiring).with_display(&panel).with_touch(&touch, None, w, h)
        .with_i2c(i2c).with_key("boot", PIN_BOOT)
        .with_audio_chip_out(PIN_I2S_DOUT, &codec)
        .with_coprocessor(CoprocessorWiring { soc: "esp32c6", enable_pin: PIN_C6_ENABLE, sdio_slot: 1, flash_mb: 4 })
        .with_sd_card(SD_PINS, Some(SdCard::formatted(64)));
    // echo reference where the ES7210 is fitted: the ES8311's OUTP through the AEC divider into ADC_MIC3_P
    // (ESP32-P4-WIFI6-Touch-LCD-4B schematic, block "AEC"); without it the ES8311 records alone
    match adc {
        Some(adc) => b.with_audio_in(PIN_I2S_DIN, &adc).with_audio_reference(PIN_I2S_DIN, PIN_I2S_DOUT, chips::audio::es7210::MIC3),
        None => b.with_audio_chip_in(PIN_I2S_DIN, &codec),
    }.ready()
}

pub fn devices() -> Vec<Device> {
    let d = |id: &str, build: fn() -> Board| Device { info: family().device(id), build: Box::new(build) };
    vec![d("esp32-p4-wifi6-touch-lcd-4b", board), d("esp32-p4-wifi6-touch-lcd-3.4c", board_3_4c), d("esp32-p4-wifi6-touch-lcd-4c", board_4c),
         d("esp32-p4-wifi6-touch-lcd-7", board_7), d("esp32-p4-wifi6-touch-lcd-8", board_8), d("esp32-p4-wifi6-touch-lcd-10.1", board_10_1),
         d("esp32-p4-wifi6-touch-lcd-4.3", board_4_3), d("esp32-p4-wifi6-touch-lcd-5", board_5), d("esp32-p4-wifi6-touch-lcd-7b", board_7b)]
}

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
