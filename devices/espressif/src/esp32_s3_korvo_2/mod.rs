//! ESP32-S3-Korvo-2 V3 with its LCD extension board (ESP32-S3-Korvo-2-LCD): an
//! ESP32-S3-WROOM-1, an ES8311 codec with an NS4150 amplifier, an ES7210 ADC with two analog
//! microphones, six keys on a resistor ladder, a TCA9554 IO expander that carries the LCD's
//! select, reset and backlight and the touch interrupt, and on the LCD board a 320 × 240 panel
//! on SPI with a TT21100 touch panel and its home circle.
//!
//! From the ESP-ADF user guide (pin allocation and IO expander tables) and esp-bsp
//! `bsp/esp32_s3_korvo_2` (pinned in the README):
//!
//! | GPIO | wired to                                | GPIO | wired to                           |
//! | ---- | --------------------------------------- | ---- | ---------------------------------- |
//! | 1, 0 | LCD SCLK, MOSI                          | 17, 18 | I2C SDA, SCL                     |
//! | 2    | LCD D/C                                 | 16, 9, 45 | I2S MCLK, BCLK, LRCK          |
//! | 48   | NS4150 enable (PA_CTRL)                 | 8    | I2S data out to the ES8311         |
//! | 5    | ADC1 channel 4: the key ladder          | 10   | I2S data in from the ES7210        |
//!
//! TCA9554 (0x20): P0 PA_CTRL (not used by the firmware here), P1 LCD_CTRL (backlight, high =
//! on), P2 LCD_RST (active low), P3 LCD_CS (active low: the SPI controller drives no select,
//! esp-bsp `BSP_LCD_CS` is NC and xiaozhi pulls P3 low), P4 TP_INT (the TT21100's interrupt, an
//! input), P5 PERI_PWR_ON, P6 and P7 the two LEDs (esp-bsp: red and blue, active high). The keys
//! pull GPIO5 to 2.41 V (REC), 1.98 V (MUTE), 1.65 V (PLAY), 1.11 V (SET), 0.82 V (VOL-) and
//! 0.38 V (VOL+), the middles of esp-bsp's windows (`bsp_button.c`). I2C: ES8311 0x18, ES7210
//! 0x40, TT21100 0x24.
//!
//! The panel: the ADF guide calls it an ILI9341, but esp-bsp and xiaozhi drive it as a
//! 320-column panel without swapping axes and xiaozhi's init sends the ILI9342's C8h unlock: an
//! ILI9342C is modelled (a guess). Both mirror its axes (esp-bsp `bsp_display.c` L140): it sits
//! half a turn round. The TT21100's x runs against the picture (esp-bsp mirror_x, L229).
//!
//! USB: GPIO19 and 20 are the S3's own USB D- and D+ (the ADF guide's pin table: "ESP_USB_DM/DP
//! (Reserve)"); xiaozhi's RNDIS build uses them as a USB host port for a 4G dongle ("this
//! development board has its own USB HOST interface", 78/xiaozhi-esp32 PR #1655). A dongle in
//! RNDIS mode (`chips::radio::rndis_4g`) sits there, supplied with the board (where its VBUS
//! comes from is not documented: a guess). Firmware that does not run the OTG controller as a
//! host never sees it.
//!
//! Not modelled: the camera connector (no sensor is part of the kit), the microSD slot (SDMMC),
//! the battery's ADC; the LEDs sit under the LCD board and are not drawn.
//! Guesses (in the README): the ladder rests at 3.3 V; the PSRAM is 8 MB.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, Shared, SpiBus, TouchMount, Wiring, EXT_PIN};
use chips::audio::es7210::Es7210;
use chips::audio::es8311::{self, Es8311};
use chips::audio::ns4150b::Ns4150b;
use chips::display::{PanelSpec, ILI9342C};
use chips::io_expander::tca9554::{Pca953x, Variant};
use chips::io_expander::IoExpander;
use chips::radio::rndis_4g::Rndis4g;
use chips::touch::tt21100::{self, Tt21100};
use std::sync::OnceLock;

pub const PIN_MOSI: u8 = 0;
pub const PIN_SCLK: u8 = 1;
pub const PIN_LCD_DC: u8 = 2;
pub const PIN_LADDER: u8 = 5;
pub const PIN_I2S_OUT: u8 = 8;
pub const PIN_I2S_IN: u8 = 10;
pub const PIN_I2C_SDA: u8 = 17;
pub const PIN_I2C_SCL: u8 = 18;
pub const PIN_PA: u8 = 48;
/// TCA9554 pins
const IO_BACKLIGHT: u8 = 1;
const IO_LCD_RESET: u8 = 2;
const IO_LCD_CS: u8 = 3;
const IO_TOUCH_INT: u8 = 4;
const IO_LED1: u8 = 6;
const IO_LED2: u8 = 7;
/// the LCD's select as the SPI bus sees it: the expander's P3
const LCD_CS: u8 = EXT_PIN + IO_LCD_CS;

const PANEL: PanelSpec = PanelSpec { upside_down: true, ..ILI9342C };

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct KorvoWiring { amp: Shared<Ns4150b>, io: Shared<Pca953x>, touch: Shared<Tt21100> }
impl Wiring for KorvoWiring {
    fn rails(&self, lines: &Lines) -> Rails {
        let pa = lines.driven(PIN_PA) == Some(true);
        self.amp.lock().unwrap().set_ctrl(pa);
        let io = self.io.lock().unwrap();
        let reset = io.output(IO_LCD_RESET) == Some(false);
        let on = |n| (io.output(n) == Some(true)) as u8 as f64;
        Rails { panel_reset: reset, touch_reset: reset, backlight: on(IO_BACKLIGHT),
                outputs: vec![("speaker", pa as u8 as f64), ("led1", on(IO_LED1)), ("led2", on(IO_LED2))], ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_PA }
    /// The touch interrupt is an input of the expander.
    fn inputs(&self, _: &Rails, _: Option<&chips::display::PanelSpec>) -> Vec<(u8, bool)> {
        let low = self.touch.lock().unwrap().int_low();
        self.io.lock().unwrap().set_input(IO_TOUCH_INT, !low);
        Vec::new()
    }
    /// The LCD's select is the expander's P3 (high while it is an input: its pull-up).
    fn ext_lines(&self) -> Vec<(u8, bool)> { vec![(LCD_CS, self.io.lock().unwrap().output(IO_LCD_CS) != Some(false))] }
}

pub fn board() -> Board {
    let (io, touch) = (shared(Pca953x::new(Variant::Tca9554)), shared(Tt21100::new()));
    let (codec, adc, amp) = (shared(Es8311::new()), shared(Es7210::new()), shared(Ns4150b::new()));
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(0x20, &io).chip(tt21100::ADDRESS, &touch).chip(es8311::address(false), &codec).chip(0x40, &adc);
    let spi = SpiBus::new(PIN_SCLK, PIN_MOSI, None).panel(PANEL, LCD_CS, PIN_LCD_DC);
    Board::new(family().device("esp32-s3-korvo-2"), KorvoWiring { amp: amp.clone(), io, touch: touch.clone() })
        .with_touch(&touch, None, 320, 240).touch_mounted(TouchMount { mirror_x: true, ..TouchMount::default() }).with_touch_key("home", 0)
        .with_ladder(PIN_LADDER, 3.3).with_ladder_key("rec", PIN_LADDER, 2.41).with_ladder_key("mute", PIN_LADDER, 1.98)
        .with_ladder_key("play", PIN_LADDER, 1.65).with_ladder_key("set", PIN_LADDER, 1.11)
        .with_ladder_key("vol-", PIN_LADDER, 0.82).with_ladder_key("vol+", PIN_LADDER, 0.38)
        // echo reference: the ES8311's DAC_AOUTLP into the ES7210's MIC3P
        // (SCH_ESP32-S3-KORVO-2_V3_0 sheet "AEC")
        .with_audio_in(PIN_I2S_IN, &adc).with_audio_chip_out_then(PIN_I2S_OUT, &codec, &amp).with_audio_reference(PIN_I2S_IN, PIN_I2S_OUT, chips::audio::es7210::MIC3)
        .with_i2c(i2c).with_spi(spi)
        .with_usb(&shared(Rndis4g::new()))
        .ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("esp32-s3-korvo-2"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;
    use esp_soc::board::BoardModel;

    fn endpoint(b: &mut Board, addr: u8) -> Box<dyn esp_periph::i2c::I2cDevice> { b.i2c_devices().into_iter().find(|(bus, a, _)| *bus == 0 && *a == addr).unwrap().2 }
    fn wr(b: &mut Board, addr: u8, reg: u8, v: u8) { let mut d = endpoint(b, addr); d.start(false); d.write(reg); d.write(v); d.stop(); b.advance_to(0); }

    /// xiaozhi's sequence: P0-P3 outputs, P0-P2 pulsed, P3 low (the LCD selected).
    #[test]
    fn the_expander_selects_resets_and_lights_the_lcd() {
        let mut b = board();
        assert!(!b.rails.panel_reset, "inputs at power-on: pulled up");
        wr(&mut b, 0x20, 0x03, 0xf0);                         // P0-P3 outputs (latches high)
        wr(&mut b, 0x20, 0x01, 0xf8);                         // P0-P2 low
        assert!(b.rails.panel_reset);
        wr(&mut b, 0x20, 0x01, 0xff);
        assert!(!b.rails.panel_reset);
        assert_eq!(b.rails.backlight, 1.0);
        wr(&mut b, 0x20, 0x01, 0xf7);                         // P3 low: the panel is selected
        let mut t = esp_soc::board::SpiTransfer { host: 3, pins: esp_soc::board::SpiPins { sclk: 1 << PIN_SCLK, mosi: 1 << PIN_MOSI, miso: None, cs: 0 },
                                                  pre: &[], pre_bits: 0, dummy_bits: 0, tx: &[0x29], tx_bits: 8, rx_bits: 0, full_duplex: false, cs_keep: false };
        b.gpio_output_at(0, &[(PIN_LCD_DC, false)], 1 << PIN_LCD_DC, 0);
        b.spi_exchange(&t);
        assert!(b.panel().unwrap().status().on, "DISPON reached the panel");
        t.tx = &[0x28];
        wr(&mut b, 0x20, 0x01, 0xff);                         // deselected
        b.spi_exchange(&t);
        assert!(b.panel().unwrap().status().on, "DISPOFF did not");
    }

    #[test]
    fn the_touch_interrupt_reaches_the_expander() {
        let mut b = board();
        b.touch(100, 100, true);
        let mut d = endpoint(&mut b, 0x20); d.start(false); d.write(0x00); d.start(true); let v = d.read(); d.stop();
        assert_eq!(v & 1 << IO_TOUCH_INT, 0, "P4 low while a report waits");
    }

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
