//! Waveshare ESP32-S3-Touch-LCD-4B: an 86-box wall panel. An ESP32-S3-WROOM-1-N16R8 drives a
//! 480 × 480 ST7701S panel through its RGB interface; the panel's 3-wire setup SPI is bit-banged
//! through a TCA9554 IO expander, which also holds the panel's and the touch controller's resets,
//! the GT911's interrupt, the amplifier's enable and the PWR key. On the same I2C bus an AXP2101,
//! an ES8311 codec (speaker through an NS4150B), an ES7210 microphone ADC, a PCF85063A clock and a
//! QMI8658 IMU.
//!
//! | GPIO | wired to                       | GPIO | wired to                            |
//! | ---- | ------------------------------ | ---- | ----------------------------------- |
//! | 0    | BOOT key (low = pressed)       | 3, 46, 17, 9 | LCD VSYNC, HSYNC, DE, PCLK    |
//! | 4    | backlight (low = bright)       | 5, 16, 7 | I2S MCLK, BCLK, LRCK              |
//! | 6    | I2S data out to the ES8311     | 15   | I2S data in from the ES7210         |
//! | 40, 41, 42, 2, 1 | LCD B1..B5         | 21, 8, 18, 45, 38, 39 | LCD G0..G5           |
//! | 10..14 | LCD R1..R5                   | 47, 48 | I2C SDA, SCL                      |
//!
//! TCA9554 (0x20): EXIO0 = LCD CS, EXIO1 = LCD SDA, EXIO2 = LCD SCL (the panel's 3-wire SPI),
//! EXIO3 = NS4150B CTRL, EXIO4 = PWR key (high = pressed, through T1), EXIO5 = touch reset,
//! EXIO6 = touch INT, EXIO7 = LCD reset.
//!
//! From the schematic (`ESP32-S3-Touch-LCD-4B.pdf`, page 1: the GPIO table, Touch LCD 4inch,
//! I/O Extensions, KEYS) and xiaozhi-esp32's board (`main/boards/waveshare/esp32-s3-touch-lcd-4b/
//! config.h`, `esp32-s3-touch-lcd-4b.cc`). The backlight converter (AP3032) takes GPIO4 into its
//! feedback node: the higher the pin's average level, the dimmer the light (xiaozhi drives it
//! inverted). The AXP2101's ALDO1 is the audio supply, which xiaozhi switches on. Not modelled:
//! the CH343P USB-UART bridge (the console is the SoC's USB).
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, Shared, SpiBus, Wiring, NO_PIN};
use chips::audio::es7210::Es7210;
use chips::audio::es8311::Es8311;
use chips::audio::ns4150b::Ns4150b;
use chips::display::st7701s::ST7701S_IPS;
use chips::io_expander::tca9554::{Pca953x, Variant as ExpanderVariant};
use chips::io_expander::IoExpander;
use chips::motion::qmi8658::Qmi8658;
use chips::power::axp2101::{Axp2101, Ldo};
use chips::rtc::pcf85063a::Pcf85063a;
use chips::touch::gt911::{self, Gt911, Gt911At, Variant as TouchVariant};
use std::sync::OnceLock;

pub const PIN_BOOT: u8 = 0;
pub const PIN_BACKLIGHT: u8 = 4;
pub const PIN_I2S_OUT: u8 = 6;
pub const PIN_I2S_IN: u8 = 15;
pub const PIN_I2C_SDA: u8 = 47;
pub const PIN_I2C_SCL: u8 = 48;

const EXIO_LCD_CS: u8 = 0;
const EXIO_LCD_SDA: u8 = 1;
const EXIO_LCD_SCL: u8 = 2;
const EXIO_PA: u8 = 3;
const EXIO_PWR_KEY: u8 = 4;
const EXIO_TOUCH_RESET: u8 = 5;
const EXIO_TOUCH_INT: u8 = 6;
const EXIO_LCD_RESET: u8 = 7;
/// The panel's setup SPI lines on the board's bus, driven by the expander (not SoC pins).
const LINE_LCD_CS: u8 = 100;
const LINE_LCD_SDA: u8 = 101;
const LINE_LCD_SCL: u8 = 102;

/// ALDO1 (the audio supply) starts on: a guess, as on Waveshare's other AXP2101 boards.
const AXP2101_OTP: &[(u8, u8)] = &[(0x90, 0x01), (0x92, 0x1c)];

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct Lcd4bWiring { pmic: Shared<Axp2101>, io: Shared<Pca953x>, pa: Shared<Ns4150b>, touch: Shared<Gt911> }
impl Wiring for Lcd4bWiring {
    fn rails(&self, lines: &Lines) -> Rails {
        let p = self.pmic.lock().unwrap();
        let io = self.io.lock().unwrap();
        let pa = io.output(EXIO_PA) == Some(true);
        self.pa.lock().unwrap().set_ctrl(pa);
        // the GT911 latches its address from INT (EXIO6) when its reset ends
        self.touch.lock().unwrap().int_driven(io.output(EXIO_TOUCH_INT));
        Rails { powered: p.powered, panel_power: true, card_power: true,
                panel_reset: io.output(EXIO_LCD_RESET) == Some(false), touch_reset: io.output(EXIO_TOUCH_RESET) == Some(false),
                backlight: 1.0 - lines.average(PIN_BACKLIGHT, 0.0),
                audio_in_power: p.ldo_on(Ldo::Aldo1), audio_out_power: true, outputs: vec![("speaker", pa as u8 as f64)] }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_BACKLIGHT }
    fn load_ma(&self, r: &Rails) -> f64 { 180.0 + 200.0 * r.backlight }
    /// The PWR key and the touch interrupt reach the SoC by polling the expander.
    fn inputs(&self, _: &Rails, _: Option<&chips::display::PanelSpec>) -> Vec<(u8, bool)> {
        let key = self.pmic.lock().unwrap().key_down();
        let touch_low = self.touch.lock().unwrap().int_low();
        let mut io = self.io.lock().unwrap();
        io.set_input(EXIO_PWR_KEY, key);
        io.set_input(EXIO_TOUCH_INT, !touch_low);
        Vec::new()
    }
}

pub fn board() -> Board {
    let (pmic, io, rtc, imu) = (shared(Axp2101::with_otp(AXP2101_OTP)), shared(Pca953x::new(ExpanderVariant::Tca9554)), shared(Pcf85063a::new()), shared(Qmi8658::new()));
    let (codec, adc, pa) = (shared(Es8311::new()), shared(Es7210::new()), shared(Ns4150b::new()));
    let touch = shared(Gt911::new(TouchVariant::Gt911, 480, 480));
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(0x34, &pmic).chip(0x20, &io).chip(0x51, &rtc).chip(0x6b, &imu)
        .chip(chips::audio::es8311::address(false), &codec).chip(0x40, &adc)
        .chip(gt911::ADDRESS, &shared(Gt911At::new(&touch, gt911::ADDRESS))).chip(gt911::ADDRESS_BACKUP, &shared(Gt911At::new(&touch, gt911::ADDRESS_BACKUP)));
    // the ST7701S takes its setup commands on 3-wire SPI through the expander, its picture from the RGB port
    let setup = SpiBus::new(LINE_LCD_SCL, LINE_LCD_SDA, None).panel(ST7701S_IPS, LINE_LCD_CS, NO_PIN);
    Board::new(family().device("esp32-s3-touch-lcd-4b"), Lcd4bWiring { pmic: pmic.clone(), io: io.clone(), pa: pa.clone(), touch: touch.clone() })
        .with_pmic(&pmic).with_rtc(&rtc).with_imu(&imu).with_touch(&touch, None, 480, 480)
        .with_key("boot", PIN_BOOT)
        // echo reference: the ES8311's OUTP into ADC_MIC3_P through the AEC divider (2.2k, 470 nF,
        // 10k/20k, 220 nF), ESP32-S3-Touch-LCD-4B schematic, block "AEC"
        .with_audio_in(PIN_I2S_IN, &adc).with_audio_chip_out_then(PIN_I2S_OUT, &codec, &pa).with_audio_reference(PIN_I2S_IN, PIN_I2S_OUT, chips::audio::es7210::MIC3)
        .with_expander_lines(&io, &[(EXIO_LCD_CS, LINE_LCD_CS), (EXIO_LCD_SDA, LINE_LCD_SDA), (EXIO_LCD_SCL, LINE_LCD_SCL)])
        .with_i2c(i2c).with_spi(setup).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("esp32-s3-touch-lcd-4b"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;
    use esp_soc::board::BoardModel;

    fn expander(b: &mut Board, out: u8) {
        let mut d = b.i2c_devices().into_iter().find(|(bus, a, _)| *bus == 0 && *a == 0x20).unwrap().2;
        d.start(false); d.write(0x01); d.write(out); d.stop();
        b.advance_to(0);
    }

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }

    /// esp_lcd's 3-wire panel IO through the expander: CS low, nine bits a word with D/C first,
    /// SDA set while SCL is low and taken on its rising edge, CS high.
    #[test]
    fn the_panel_takes_commands_bit_banged_through_the_expander() {
        let mut b = board();
        let mut d = b.i2c_devices().into_iter().find(|(bus, a, _)| *bus == 0 && *a == 0x20).unwrap().2;
        d.start(false); d.write(0x03); d.write(0x50); d.stop();       // EXIO0..3, 5, 7 outputs
        let mut out = 0x80 | 0x01;                                        // LCD out of reset, CS high
        expander(&mut b, out);
        fn word(b: &mut Board, out: &mut u8, dc: bool, byte: u8) {
            let bits = (dc as u16) << 8 | byte as u16;
            for i in (0..9).rev() {
                let sda = bits >> i & 1 != 0;
                *out = (*out & !0x06) | if sda { 0x02 } else { 0 };
                expander(b, *out);
                *out |= 0x04;
                expander(b, *out);
            }
            *out &= !0x04;
            expander(b, *out);
        }
        out &= !0x01;
        expander(&mut b, out);                                            // CS low
        word(&mut b, &mut out, false, 0x11);                              // SLPOUT
        word(&mut b, &mut out, false, 0x29);                              // DISPON
        out |= 0x01;
        expander(&mut b, out);
        let st = b.panel().unwrap().status();
        assert!(st.on && !st.sleeping, "{st:?}");
    }
}
