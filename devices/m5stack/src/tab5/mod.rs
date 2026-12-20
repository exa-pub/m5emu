//! M5Stack Tab5: an ESP32-P4 (v1.x silicon; the `tab5-p4x` builds are for v3) with 16 MB of flash and
//! 32 MB of PSRAM, a 5" 720 × 1280 panel on MIPI-DSI, and an ESP32-C6 for Wi-Fi on SDIO slot 1
//! (CLK 12, CMD 13, D0..D3 11..8: xiaozhi's `config.json`). The internal I2C bus (SDA 31, SCL 32,
//! M5Tab5-UserDemo `bsp/m5stack_tab5.h`) carries two PI4IOE5V6408 expanders (0x43, 0x44: LCD and
//! touch resets, speaker enable, Wi-Fi power), the GT911 touch of the ILI9881C panel (at 0x14 from
//! power-on; INT on GPIO 23), the ES8388 (0x10) that plays I2S DOUT 26, the ES7210 (0x40)
//! that records onto DIN 28, the BMI270 (0x68), the RX8130CE (0x32) and the INA226 (0x41).
//! Modelled: the panel revisions with the ILI9881C and GT911 (units before 2025-10) and with the
//! ST7123 TDDI, its touch half at 0x55 (2025-10 to 2026-04; `tab5-st7123`) and with the ST7121
//! (from 2026-04-28; `tab5-st7121`). Not modelled:
//! the C6's power switch (expander 0x44 P0, `WLAN_PWR_EN`): the C6 runs from power-on; the
//! backlight (LEDC on GPIO 22, not modelled on the P4) is taken as on.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, SdPins, Shared, Wiring};
use chips::audio::es7210::Es7210;
use chips::audio::es8388::{self, Es8388};
use chips::display::{ili9881c::ILI9881C_720X1280, st7121::ST7121_720X1280, st7123::ST7123_720X1280, Panel, PanelSpec};
use chips::io_expander::pi4ioe5v6408::Pi4ioe5v6408;
use chips::io_expander::IoExpander;
use chips::motion::bmi270::Bmi270;
use chips::power::ina226::Ina226;
use chips::rtc::rx8130ce::Rx8130ce;
use chips::touch::gt911::{self, Gt911, Gt911At, Variant};
use chips::touch::st7123::{self, St7123};
use esp_soc::coproc::CoprocessorWiring;
use chips::storage::sdcard::SdCard;
use std::sync::OnceLock;

/// the microSD socket on SD slot 0's IO MUX pins: CLK 43, CMD 44, D0..D3 39..42 (ESP-BSP `m5stack_tab5.h`
/// `BSP_SD_*`)
pub const SD_PINS: SdPins = SdPins { clk: 43, cmd: 44, data: [39, 40, 41, 42] };

pub const PIN_I2C_SDA: u8 = 31;
pub const PIN_I2C_SCL: u8 = 32;
pub const PIN_I2S_DOUT: u8 = 26;
pub const PIN_I2S_DIN: u8 = 28;
pub const PIN_TOUCH_INT: u8 = 23;
/// no GPIO switches the C6 on the Tab5 (an expander pin does): a pin the board leaves alone
pub const PIN_C6_ENABLE: u8 = 49;

pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

/// expander 0x43's pins on the panel's and the touch's resets (active low; xiaozhi's
/// `ResetLcdAndTouch`: P4 LCD_RST, P5 TP_RST)
const IO_LCD_RST: u8 = 4;
const IO_TP_RST: u8 = 5;

#[derive(emu_snap::Snap)]
struct Tab5Wiring { io1: Shared<Pi4ioe5v6408> }
impl Wiring for Tab5Wiring {
    fn rails(&self, _: &Lines) -> Rails {
        let io = self.io1.lock().unwrap();
        Rails { powered: true, panel_power: true, backlight: 1.0, panel_reset: io.output(IO_LCD_RST) == Some(false),
                touch_reset: io.output(IO_TP_RST) == Some(false), ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 0 }
    fn load_ma(&self, _: &Rails) -> f64 { 400.0 }
}

/// The panel revision: its controller and, for a TDDI, which one answers at 0x55.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Glass { Ili9881c, Tddi(PanelSpec, st7123::Variant) }

pub fn board() -> Board { build("tab5", Glass::Ili9881c) }
pub fn board_p4x() -> Board { build("tab5-p4x", Glass::Ili9881c) }
pub fn board_st7123() -> Board { build("tab5-st7123", Glass::Tddi(ST7123_720X1280, st7123::Variant::St7123)) }
pub fn board_st7121() -> Board { build("tab5-st7121", Glass::Tddi(ST7121_720X1280, st7123::Variant::St7121)) }
fn build(id: &str, glass: Glass) -> Board {
    let panel = shared(Panel::new(match glass { Glass::Ili9881c => ILI9881C_720X1280, Glass::Tddi(spec, _) => spec }));
    let io1 = shared(Pi4ioe5v6408::new());
    let (codec, adc, rtc) = (shared(Es8388::new(es8388::Output::Out1)), shared(Es7210::new()), shared(Rx8130ce::new()));
    let mut i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL)
        .chip(0x43, &io1).chip(0x44, &shared(Pi4ioe5v6408::new()))
        .chip(es8388::address(false), &codec).chip(0x40, &adc)
        .chip(0x68, &shared(Bmi270::new())).chip(0x32, &rtc).chip(0x41, &shared(Ina226::new()));
    // the board's clock: `--epoch` and the page set it, instead of the host's wall clock
    let b = Board::new(family().device(id), Tab5Wiring { io1: io1.clone() }).with_display(&panel).with_rtc(&rtc);
    let b = if let Glass::Tddi(_, variant) = glass {
        // the TDDI's touch half on the same bus (xiaozhi `m5stack_tab5.cc`: probed at 0x55 first)
        let touch = shared(St7123::new(variant, 720, 1280));
        i2c = i2c.chip(st7123::ADDRESS, &touch);
        b.with_touch(&touch, Some(PIN_TOUCH_INT), 720, 1280)
    } else {
        let touch = shared(Gt911::new(Variant::Gt911, 720, 1280));
        // the touch answers at 0x14 from power-on: the firmware probes that address before it resets
        // the GT911 (M5Tab5-UserDemo `bsp_detect_display_type`), so the board straps INT high (a guess
        // from the firmware's behaviour; the schematic's pull is not read)
        touch.lock().unwrap().addr = gt911::ADDRESS_BACKUP;
        i2c = i2c.chip(gt911::ADDRESS, &shared(Gt911At::new(&touch, gt911::ADDRESS)))
            .chip(gt911::ADDRESS_BACKUP, &shared(Gt911At::new(&touch, gt911::ADDRESS_BACKUP)));
        b.with_touch(&touch, Some(PIN_TOUCH_INT), 720, 1280)
    };
    b
        // the same strap when the firmware resets the touch without driving INT
        .with_pull(PIN_TOUCH_INT, true)
        .with_i2c(i2c)
        // echo reference: the ES8388's HPOUT_L through R41 (0 Ω) into AEC_P, C83, the ES7210's MIC3P
        // (Tab5_Schematics_PDF sheet 4); the model takes the codec's first output for it
        .with_audio_chip_out(PIN_I2S_DOUT, &codec).with_audio_in(PIN_I2S_DIN, &adc).with_audio_reference(PIN_I2S_DIN, PIN_I2S_DOUT, chips::audio::es7210::MIC3)
        .with_coprocessor(CoprocessorWiring { soc: "esp32c6", enable_pin: PIN_C6_ENABLE, sdio_slot: 1, flash_mb: 4 })
        .with_sd_card(SD_PINS, Some(SdCard::formatted(64)))
        .ready()
}

pub fn devices() -> Vec<Device> {
    vec![Device { info: family().device("tab5"), build: Box::new(board) }, Device { info: family().device("tab5-p4x"), build: Box::new(board_p4x) },
         Device { info: family().device("tab5-st7123"), build: Box::new(board_st7123) }, Device { info: family().device("tab5-st7121"), build: Box::new(board_st7121) }]
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }

    /// The RX8130CE is the board's clock, so `--epoch` sets it (else it starts at the host's time).
    #[test]
    fn the_clock_is_the_boards() { for d in devices() { assert!((d.build)().rtc.is_some(), "{}", d.info.id); } }
}
