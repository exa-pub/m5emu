//! Waveshare ESP32-S3-RGB-Matrix: an ESP32-S3-WROOM-2-N32R16V (32 MB octal flash, 16 MB octal
//! PSRAM) on a HUB75 driver board behind a 64 × 64 LED panel, an ES8311 codec with an NS4150B
//! amplifier, an ES7210 with two microphones, a PCF85063A clock, an SHTC3 and a QMI8658 on one I2C
//! bus, a microSD slot and BOOT. The firmware drives the panel's HUB75 lines from LCD_CAM in i80
//! mode: a circular GDMA chain of 16-bit words (colour bits, row address, LAT and OE) with the
//! LCD's WR as the panel's CLK.
//!
//! | GPIO | wired to                         | GPIO | wired to                           |
//! | ---- | -------------------------------- | ---- | ---------------------------------- |
//! | 4, 5, 6 | HUB75 R1, G1, B1              | 7, 15, 16 | HUB75 R2, G2, B2              |
//! | 18, 8, 3, 42, 9 | HUB75 A, B, C, D, E   | 41, 40, 2 | HUB75 CLK, LAT, OE            |
//! | 47, 48 | I2C SDA, SCL (ES8311 0x18, ES7210 0x40, PCF85063A 0x51, QMI8658 0x6b, SHTC3 0x70) | 11 | NS4150B CTRL (high = on) |
//! | 12, 43, 38 | I2S MCLK, BCLK, WS          | 21, 39 | I2S data to the ES8311, from the ES7210 |
//! | 1, 44, 17 | microSD CLK, CMD, D0 (SDMMC, one line) | 0 | BOOT key (low = pressed)   |
//!
//! Pins from xiaozhi-esp32 `main/boards/waveshare/esp32-s3-rgb-matrix/config.h`
//! (<https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/boards/waveshare/esp32-s3-rgb-matrix/config.h>)
//! and Waveshare's IDF demo, `example/idf_v5.5.2/sdkconfig.defaults` and the BSP's
//! `include/bsp/config.h` (the microSD lines)
//! (<https://github.com/waveshareteam/ESP32-S3-RGB-Matrix/tree/6e92fbe4f982d078150fa901fcc48e3f19b59313/example/idf_v5.5.2>).
//!
//! The panel: xiaozhi's config.h names a 64 × 64 panel with FM6126A drivers and two-scan wiring
//! (1/32); Waveshare's factory test drives the same panel size (its log: "Panel: 64x64, Layout:
//! 1x1"). WLED sets the size from a configuration the user saves, so its images do not decide it.
//!
//! Guesses (README, known discrepancies): the SHTC3 at its datasheet address 0x70 and the
//! QMI8658 at 0x6b; the flash part (an MXIC octal part, `device.toml`).
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, SdPins, Shared, Wiring, NC};
use chips::audio::es7210::Es7210;
use chips::audio::es8311::{self, Es8311};
use chips::audio::ns4150b::Ns4150b;
use chips::display::fm6126a;
use chips::motion::qmi8658::Qmi8658;
use chips::rtc::pcf85063a::Pcf85063a;
use chips::sensor::shtc3::{Shtc3, Variant as Shtc3Variant};
use chips::storage::sdcard::SdCard;
use std::sync::OnceLock;

pub const PIN_BOOT: u8 = 0;
pub const PIN_I2C_SDA: u8 = 47;
pub const PIN_I2C_SCL: u8 = 48;
pub const PIN_I2S_DOUT: u8 = 21;
pub const PIN_I2S_DIN: u8 = 39;
pub const PIN_PA: u8 = 11;
/// The HUB75 connector: R1 G1 B1 R2 G2 B2, A B C D E, LAT, OE, CLK
pub const HUB75_PINS: [u8; 14] = [4, 5, 6, 7, 15, 16, 18, 8, 3, 42, 9, 40, 2, 41];
pub const SD_PINS: SdPins = SdPins { clk: 1, cmd: 44, data: [17, NC, NC, NC] };

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct MatrixWiring { pa: Shared<Ns4150b> }
impl Wiring for MatrixWiring {
    fn rails(&self, l: &Lines) -> Rails {
        let pa = l.driven(PIN_PA) == Some(true);
        self.pa.lock().unwrap().set_ctrl(pa);
        Rails { outputs: vec![("speaker", pa as u8 as f64)], ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { 1 << PIN_PA }
    fn load_ma(&self, _: &Rails) -> f64 { 120.0 }
}

pub fn board() -> Board {
    let (rtc, imu, env) = (shared(Pcf85063a::new()), shared(Qmi8658::new()), shared(Shtc3::new(Shtc3Variant::Shtc3)));
    let (codec, adc, pa) = (shared(Es8311::new()), shared(Es7210::new()), shared(Ns4150b::new()));
    let panel = shared(fm6126a::panel("FM6126A 64x64", 64, 64, &[(0, 0)], 64, 64));
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(es8311::address(false), &codec).chip(0x40, &adc)
        .chip(0x51, &rtc).chip(0x6b, &imu).chip(0x70, &env);
    Board::new(family().device("esp32-s3-rgb-matrix"), MatrixWiring { pa: pa.clone() })
        .with_hub75(&panel, HUB75_PINS)
        .with_rtc(&rtc).with_imu(&imu).with_env(&env).with_key("boot", PIN_BOOT)
        .with_audio_in(PIN_I2S_DIN, &adc).with_audio_chip_out_then(PIN_I2S_DOUT, &codec, &pa)
        .with_sd_card(SD_PINS, Some(SdCard::formatted(64)))
        .with_i2c(i2c).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("esp32-s3-rgb-matrix"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;
    use chips::display::hub75::line;
    use esp_soc::board::{BoardModel, I80Pins};

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }

    #[test]
    fn every_chip_answers_on_the_bus() {
        let mut b = board();
        let addrs: Vec<u8> = BoardModel::i2c_devices(&mut b).into_iter().map(|(_, a, _)| a).collect();
        for a in [0x18, 0x40, 0x51, 0x6b, 0x70] { assert!(addrs.contains(&a), "{a:#x}"); }
    }

    /// The LCD's data signals reach the panel by the pins the GPIO matrix routes them to, in
    /// esp-hub75's order (`gdma_dma.cpp` `configure_gpio`: D0..D12 = R1 G1 B1 R2 G2 B2 A..E LAT OE,
    /// WR = CLK), and the panel shows a red top row.
    #[test]
    fn the_lcd_stream_lights_the_panel() {
        let mut b = board();
        let mut pins = I80Pins { wr: 1 << HUB75_PINS[13], ..I80Pins::default() };
        for (k, &p) in HUB75_PINS[..13].iter().enumerate() { pins.data[k] = p; }
        assert!(b.lcd_stream_wanted(0));
        for _ in 0..3 {
            for row in 0..32u16 {
                // a row's data is shifted in while the row before it is shown, and latched at the end
                let shown = (row + 31) % 32;
                let mut words: Vec<u16> = (0..64).map(|_| shown << line::ADDR_SHIFT | if row == 0 { line::R1 } else { 0 }).collect();
                words[63] |= line::LAT;
                b.lcd_stream(0, &pins, &words);
            }
        }
        let (w, h, frame, _) = b.display().unwrap();
        assert_eq!((w, h), (64, 64));
        assert!(frame[..64].iter().all(|&px| px & 0xf800 == 0xf800), "{:04x}", frame[0]);
        assert!(frame[64..].iter().all(|&px| px == 0));
    }
}
