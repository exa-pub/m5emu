//! LILYGO T-Display-P4 (TFT version): an ESP32-P4 (v1.x silicon for the images LILYGO publishes,
//! which accept chip revisions up to 1.99) with 16 MB of flash and 32 MB of PSRAM, the 4.05"
//! 540 × 1168 HI8561 on MIPI-DSI, and two I2C buses (xiaozhi's `boards/lilygo/t-display-p4`,
//! `t_display_p4_config.h`): on SDA 7 / SCL 8 the XL9535 expander (0x20) that switches the 3.3 V
//! and 5 V rails, the screen's reset (IO2), the touch reset (IO3) and the ESP32-C6's enable (IO14),
//! with the HI8561's touch half (0x68), the PCF8563 (0x51) and the BQ27220 (0x55); on SDA 20 / SCL
//! 21 the ES8311 (0x18; I2S MCLK 13, BCLK 12, WS 9, DOUT 10, DIN 11). The ESP32-C6 co-processor
//! hangs on SD slot 1 (CLK 18, CMD 19, D0..D3 14..17) and its enable on the expander's IO14.
//! Not modelled: the backlight's PWM (GPIO 51; taken as on), the ICM-20948, the AW86224 haptics,
//! the SX1262, the GPS and the camera.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, Shared, Wiring};
use chips::audio::es8311::{self, Es8311};
use chips::display::{hi8561::HI8561_540X1168, Panel};
use chips::io_expander::{xl9535::Pca953x, IoExpander};
use chips::touch::hi8561::{self, Hi8561Touch};
use chips::rtc::pcf8563::Pcf8563;
use chips::storage::sdcard::SdCard;
use esp_soc::coproc::{CoprocessorWiring, BOARD_ENABLE};
use std::sync::OnceLock;

pub const PIN_I2C1_SDA: u8 = 7;
pub const PIN_I2C1_SCL: u8 = 8;
pub const PIN_I2S_OUT: u8 = 10;
pub const PIN_I2S_IN: u8 = 11;
pub const PIN_I2C2_SDA: u8 = 20;
pub const PIN_I2C2_SCL: u8 = 21;
pub const PIN_BOOT: u8 = 35;
/// The XL9535's interrupt output (ALL_INT), and its pins the model follows (lilygo_device_driver
/// at the commit LilygoBox v1.2.4 pins, `src/device/t_display_p4/v1/config.h` L33-L56,
/// <https://github.com/Xinyuan-LilyGO/lilygo_device_driver/blob/82e87b0cab7269b6bda6073e7a9f055a753a4d07/src/device/t_display_p4/v1/config.h#L33-L56>):
/// the touch reset (TP_RSTN, active low, L244-L245), the touch interrupt (TP_INT, an input) and
/// the ESP32-C6's enable (C6_ESP_EN).
pub const PIN_XL9535_INT: u8 = 5;
const IO_TOUCH_RESET: u8 = 3;
const IO_TOUCH_INT: u8 = 4;
const IO_C6_ENABLE: u8 = 14;
/// The microSD socket on SD slot 0's IO MUX pins, four data lines: CLK 43, CMD 44, D0..D3 39..42
/// (lilygo_device_driver a47cf73e, `src/device/t_display_p4/t_display_p4_config.h` L141-170;
/// xiaozhi 8b51b123 `t_display_p4_config.h` L100-127). Its supply is the XL9535's IO15, active low
/// (`kSdPowerEn`, config.h L49; driver.cpp L1568-1571), taken as on like the expander's other lines.
pub const SD_PINS: board_kit::SdPins = board_kit::SdPins { clk: 43, cmd: 44, data: [39, 40, 41, 42] };

pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

/// The touch reset, the touch interrupt and the C6's enable follow the XL9535; the rails it
/// switches and the screen's reset are taken as on.
#[derive(emu_snap::Snap)]
struct TDisplayP4Wiring { io: Shared<Pca953x>, touch: Shared<Hi8561Touch> }
impl Wiring for TDisplayP4Wiring {
    fn rails(&self, _: &Lines) -> Rails {
        let touch_reset = self.io.lock().unwrap().output(IO_TOUCH_RESET) == Some(false);
        Rails { powered: true, panel_power: true, touch_reset, backlight: 1.0, ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 0 }
    fn load_ma(&self, _: &Rails) -> f64 { 300.0 }
    /// TP_INT is an input of the expander, whose ALL_INT reaches GPIO 5.
    fn inputs(&self, _: &Rails, _: Option<&chips::display::PanelSpec>) -> Vec<(u8, bool)> {
        let low = self.touch.lock().unwrap().int_low();
        let mut io = self.io.lock().unwrap();
        io.set_input(IO_TOUCH_INT, !low);
        vec![(PIN_XL9535_INT, !io.int_low())]
    }
    /// C6_ESP_EN has a 10 kΩ resistor and 1 µF beside it (R26, C59 on the V1.0 schematic,
    /// `project/T-Display-P4_V1.0(H0405S002T002-V0)_202601061148.pdf` in Xinyuan-LilyGO/T-Display-P4
    /// 56d80c29), taken as the pull-up an ESP32-C6 module's EN wants (a guess from the text of the
    /// PDF): enabled while the expander's pin is an input, and while it drives it high.
    fn coprocessor_enable(&self) -> bool { self.io.lock().unwrap().output(IO_C6_ENABLE) != Some(false) }
}

pub fn board() -> Board {
    let panel = shared(Panel::new(HI8561_540X1168));
    let (expander, rtc, codec) = (shared(chips::io_expander::xl9535::new()), shared(Pcf8563::new()), shared(Es8311::new()));
    let touch = shared(Hi8561Touch::new(540, 1168));
    // a 1500 mAh cell at 80 % (a guess: no battery is specified)
    let gauge = shared(chips::power::bq27220::Bq27220::new(chips::power::Cell::new(1500.0, 0.8)));
    let i2c1 = I2cBus::new(PIN_I2C1_SDA, PIN_I2C1_SCL).chip(0x20, &expander).chip(hi8561::ADDRESS, &touch).chip(0x51, &rtc).chip(0x55, &gauge);
    let i2c2 = I2cBus::new(PIN_I2C2_SDA, PIN_I2C2_SCL).chip(es8311::address(false), &codec);
    Board::new(family().device("t-display-p4"), TDisplayP4Wiring { io: expander, touch: touch.clone() })
        .with_display(&panel).with_touch(&touch, None, 540, 1168).with_rtc(&rtc).with_key("boot", PIN_BOOT)
        .with_audio_chip_out(PIN_I2S_OUT, &codec).with_audio_chip_in(PIN_I2S_IN, &codec)
        .with_i2c(i2c1).with_i2c(i2c2)
        .with_sd_card(SD_PINS, Some(SdCard::formatted(64)))
        // the ESP32-C6-MINI-1U (4 MB) on SD slot 1 (config.h L160-L189: CLK 18, CMD 19, D0..D3 14..17)
        .with_coprocessor(CoprocessorWiring { soc: "esp32c6", enable_pin: BOARD_ENABLE, sdio_slot: 1, flash_mb: 4 })
        .ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("t-display-p4"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;
    use esp_soc::board::BoardModel;
    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }

    fn endpoint(b: &mut Board, addr: u8) -> Box<dyn esp_periph::i2c::I2cDevice> { b.i2c_devices().into_iter().find(|(bus, a, _)| *bus == 0 && *a == addr).unwrap().2 }
    fn wr(b: &mut Board, addr: u8, bytes: &[u8]) -> bool {
        let mut d = endpoint(b, addr);
        let ack = d.start(false);
        for &x in bytes { d.write(x); }
        d.stop();
        b.advance_to(0);
        ack
    }

    /// LILYGO's `InitXl9535` and `InitHi8561Touch`: IO14 latched low then made an output holds
    /// the C6 off; IO3 pulsed low resets the touch half, which NACKs meanwhile.
    #[test]
    fn the_expander_drives_the_c6_enable_and_the_touch_reset() {
        let mut b = board();
        assert_eq!(b.coprocessor_enable(), Some(true), "pulled up while IO14 is an input");
        wr(&mut b, 0x20, &[0x03, 0xbf]);                 // output port 1: IO14 low
        wr(&mut b, 0x20, &[0x07, 0xbf]);                 // configuration port 1: IO14 an output
        assert_eq!(b.coprocessor_enable(), Some(false));
        wr(&mut b, 0x20, &[0x03, 0xff]);
        assert_eq!(b.coprocessor_enable(), Some(true));
        wr(&mut b, 0x20, &[0x02, 0xf7]);                 // output port 0: IO3 low
        wr(&mut b, 0x20, &[0x06, 0xf7]);                 // IO3 an output
        assert!(b.rails.touch_reset);
        assert!(!wr(&mut b, hi8561::ADDRESS, &[0xf3]), "the touch half is in reset");
        wr(&mut b, 0x20, &[0x02, 0xff]);
        assert!(!b.rails.touch_reset);
        assert!(wr(&mut b, hi8561::ADDRESS, &[0xf3]));
    }
}
