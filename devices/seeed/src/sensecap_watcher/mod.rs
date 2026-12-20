//! Seeed Studio SenseCAP Watcher: an ESP32-S3R8 (8 MB octal PSRAM) with 32 MB of flash, a 1.45"
//! 412 × 412 round SPD2010 on quad SPI with its integrated touch, a Himax HX6538 (WiseEye2)
//! running Seeed's SSCMA vision firmware with an OV5647 on its own MIPI port, an ES8311 codec with
//! an NS4150-type amplifier, an ES7243E microphone ADC, a TCA9555 expander for the supplies and
//! slow lines, a PCF8563, a scroll wheel, a WS2813 RGB LED and a microSD slot.
//!
//! Pins from Seeed's BSP (`components/sensecap-watcher/include/sensecap-watcher.h`) as xiaozhi
//! carries it (`boards/sensecap-watcher/config.h`): the general I2C on SDA 47, SCL 48 with the
//! TCA9555 (0x21), the ES8311 (0x18), the ES7243E (0x14) and the PCF8563 (0x51); the touch I2C on
//! SDA 39, SCL 38 with the SPD2010's touch (0x53); the LCD's QSPI on PCLK 7, D0 9, D1 1, D2 14,
//! D3 13, CS 45, no reset line, the backlight on GPIO8; SPI2 on SCLK 4, MOSI 5, MISO 6 with the
//! microSD (CS 46) and the HX6538 (CS 21); I2S MCLK 10, BCLK 11, WS 12, DIN 15, DOUT 16; the wheel's
//! encoder on GPIO41 (A) and 42 (B); the LED on GPIO40; the cell through a 62k / 20k divider on
//! GPIO3 (ADC1 channel 2). The TCA9555: inputs P0.0 charging, P0.1
//! standby, P0.2 VBUS, P0.3 the wheel's button, P0.4 the card detect, P0.5 the touch interrupt,
//! P0.6 the HX6538's SYNC (high while it has data for the host); outputs P1.0 the card's supply, P1.1 the LCD's, P1.2 the system's,
//! P1.3 the HX6538's, P1.4 the amplifier's enable, P1.6 Grove, P1.7 the battery ADC; P0.7 the
//! HX6538's reset (active low, `sscma_client` `reset_active_high = false`).
//!
//! The HX6538 is modelled at its SSCMA protocol (`chips::dsp::hx6538`). Guesses: the card detect
//! reads low with a card in; the charging, standby and VBUS lines read high; the wheel's button
//! reads low while pressed; which way A leads when turned clockwise; the cell's divider reads
//! whatever P1.7 does (its switch is not modelled) and the charger has no model
//! (`board_kit::Battery`).
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, Shared, SpiBus, Wiring, NO_PIN};
use chips::audio::es7243e::Es7243e;
use chips::audio::es8311::{self, Es8311};
use chips::audio::ns4150b::Ns4150b;
use chips::display::spd2010::SPD2010;
use chips::dsp::hx6538::Hx6538;
use chips::io_expander::tca9555::{self, Pca953x};
use chips::io_expander::IoExpander;
use chips::rtc::pcf8563::Pcf8563;
use chips::storage::sdcard::SdCard;
use chips::touch::spd2010::{self as touch, Spd2010Touch};
use std::sync::OnceLock;

pub const PIN_LCD_D1: u8 = 1;
pub const PIN_BATTERY_ADC: u8 = 3;
pub const PIN_SPI_SCLK: u8 = 4;
pub const PIN_SPI_MOSI: u8 = 5;
pub const PIN_SPI_MISO: u8 = 6;
pub const PIN_LCD_PCLK: u8 = 7;
pub const PIN_BACKLIGHT: u8 = 8;
pub const PIN_LCD_D0: u8 = 9;
pub const PIN_I2S_IN: u8 = 15;
pub const PIN_I2S_OUT: u8 = 16;
pub const PIN_AI_CS: u8 = 21;
pub const PIN_TOUCH_SCL: u8 = 38;
pub const PIN_TOUCH_SDA: u8 = 39;
pub const PIN_LED: u8 = 40;
pub const PIN_ENC_A: u8 = 41;
pub const PIN_ENC_B: u8 = 42;
pub const PIN_LCD_CS: u8 = 45;
pub const PIN_SD_CS: u8 = 46;
pub const PIN_I2C_SDA: u8 = 47;
pub const PIN_I2C_SCL: u8 = 48;
/// expander pins
pub const IO_WHEEL_KEY: u8 = 3;
pub const IO_SD_DETECT: u8 = 4;
pub const IO_TOUCH_INT: u8 = 5;
pub const IO_AI_SYNC: u8 = 6;
pub const IO_AI_RESET: u8 = 7;
pub const IO_PWR_SD: u8 = 8;
pub const IO_PWR_LCD: u8 = 9;
pub const IO_PWR_AI: u8 = 11;
pub const IO_PWR_PA: u8 = 12;

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct WatcherWiring { io: Shared<Pca953x>, ai: Shared<Hx6538>, amp: Shared<Ns4150b>, touch: Shared<Spd2010Touch> }
impl Wiring for WatcherWiring {
    fn rails(&self, lines: &Lines) -> Rails {
        let mut io = self.io.lock().unwrap();
        let on = |n: u8| io.output(n) == Some(true);
        let (sd, lcd, ai, pa) = (on(IO_PWR_SD), on(IO_PWR_LCD), on(IO_PWR_AI), on(IO_PWR_PA));
        let reset = io.output(IO_AI_RESET) == Some(false);
        let sync = {
            let mut a = self.ai.lock().unwrap();
            a.set_powered(ai);
            a.set_reset(reset);
            a.data_ready()
        };
        self.amp.lock().unwrap().set_ctrl(pa);
        // the lines the expander reads
        io.set_input(IO_TOUCH_INT, !self.touch.lock().unwrap().int_low());
        io.set_input(IO_AI_SYNC, sync);
        io.set_input(IO_SD_DETECT, false);
        for n in 0..3 { io.set_input(n, true); }
        Rails { panel_power: lcd, card_power: sd, backlight: if lcd { lines.average(PIN_BACKLIGHT, 0.0) } else { 0.0 },
                outputs: vec![("speaker", pa as u8 as f64)], ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_BACKLIGHT }
}

pub fn board() -> Board {
    let (io, codec, adc, amp, rtc) = (shared(tca9555::new()), shared(Es8311::new()), shared(Es7243e::new()), shared(Ns4150b::new()), shared(Pcf8563::new()));
    let (ai, tp) = (shared(Hx6538::new()), shared(Spd2010Touch::new()));
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(0x21, &io).chip(es8311::address(false), &codec).chip(0x14, &adc).chip(0x51, &rtc);
    let touch_bus = I2cBus::new(PIN_TOUCH_SDA, PIN_TOUCH_SCL).chip(touch::ADDRESS, &tp);
    let lcd = SpiBus::new(PIN_LCD_PCLK, PIN_LCD_D0, None).panel(SPD2010, PIN_LCD_CS, NO_PIN);
    let spi2 = SpiBus::new(PIN_SPI_SCLK, PIN_SPI_MOSI, Some(PIN_SPI_MISO)).card(PIN_SD_CS, Some(SdCard::formatted(64))).device(&ai, PIN_AI_CS, None);
    let wiring = WatcherWiring { io: io.clone(), ai: ai.clone(), amp: amp.clone(), touch: tp.clone() };
    Board::new(family().device("sensecap-watcher"), wiring)
        .with_touch(&tp, None, 412, 412).with_rtc(&rtc)
        .with_expander_key("press", &io, IO_WHEEL_KEY).with_encoder("wheel", PIN_ENC_A, PIN_ENC_B)
        .with_strip("led", PIN_LED, 1)
        // the cell through 62k over 20k (xiaozhi `config.h` BSP_BAT_VOL_RATIO, BSP_BAT_ADC_CHAN)
        .with_battery_divider(PIN_BATTERY_ADC, 20.0 / 82.0)
        .with_audio_chip_in(PIN_I2S_IN, &adc).with_audio_chip_out_then(PIN_I2S_OUT, &codec, &amp)
        .with_i2c(i2c).with_i2c(touch_bus).with_spi(lcd).with_spi(spi2).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("sensecap-watcher"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;
    use esp_soc::board::BoardModel;

    #[test]
    fn the_expander_powers_the_lcd() {
        let mut b = board();
        assert!(!b.rails.panel_power);
        let mut io = b.i2c_devices().into_iter().find(|(bus, a, _)| *bus == 0 && *a == 0x21).unwrap().2;
        // configuration port 1 all outputs, output port 1 with P1.1 high (esp_io_expander_tca95xx_16bit)
        for (r, v) in [(0x07u8, 0x00u8), (0x03, 0x02)] { io.start(false); io.write(r); io.write(v); io.stop(); }
        b.advance_to(240_000_000);
        assert!(b.rails.panel_power);
    }

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
