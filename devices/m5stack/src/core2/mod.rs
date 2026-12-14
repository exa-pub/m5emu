//! M5Stack Core2: an ESP32-D0WDQ6-V3 with 16 MB flash and 8 MB PSRAM, a 320 × 240 ILI9342C on
//! VSPI shared with the microSD slot, an FT6336U touch panel whose lower 40 rows are the three
//! "buttons", a power chip that supplies and resets nearly everything else, a BM8563 clock, an
//! IMU, an NS4168 I2S amplifier and an SPM1423 PDM microphone.
//!
//! | revision | power chip           | IMU     |
//! | -------- | -------------------- | ------- |
//! | v1.0     | AXP192               | MPU6886 |
//! | v1.1     | AXP2101 + INA3221    | MPU6886 |
//! | v1.3     | AXP192               | BMI270  |
//!
//! | GPIO | wired to                    | GPIO | wired to                         |
//! | ---- | --------------------------- | ---- | -------------------------------- |
//! | 4    | microSD CS                  | 21   | internal I2C SDA                 |
//! | 5    | LCD CS                      | 22   | internal I2C SCL                 |
//! | 15   | LCD D/C                     | 23   | SPI MOSI (LCD SDA, SD DI)        |
//! | 18   | SPI SCK                     | 38   | SPI MISO (SD DO, LCD SDO)        |
//! | 39   | touch INT (active low)      | 0, 2, 12, 34 | I2S: LRCK / PDM clock, data out, BCLK, PDM data in |
//!
//! AXP192: DCDC3 = backlight, LDO2 = LCD and SD supply, LDO3 = vibration motor, GPIO1 = green
//! LED (low = lit), GPIO2 = amplifier enable, GPIO4 = LCD and touch reset, EXTEN = 5 V boost.
//!
//! AXP2101: BLDO1 = backlight, ALDO4 = LCD and SD supply, DLDO1 = vibration motor, ALDO3 =
//! amplifier enable, ALDO2 = LCD and touch reset (off = in reset), BLDO2 = 5 V boost.
use board_kit::{rect, shared, Board, ChipInfo, Device, DeviceInfo, I2cBus, KeyKind, KeyLook, LampLook, Lines, Look, Package, Rails, Shared, SpiBus, Wiring};
use chips::power::axp192::Axp192;
use chips::power::axp2101::{Axp2101, Ldo};
use chips::rtc::bm8563::Bm8563;
use chips::motion::bmi270::Bmi270;
use chips::touch::ft6336u::Ft6336u;
use chips::power::ina3221::Ina3221;
use chips::motion::mpu6886::Mpu6886;
use chips::display::ILI9342C;
use chips::power::PowerChip;
use chips::storage::sdcard::SdCard;

pub const PIN_SD_CS: u8 = 4;
pub const PIN_LCD_CS: u8 = 5;
pub const PIN_LCD_DC: u8 = 15;
pub const PIN_SCLK: u8 = 18;
pub const PIN_I2C_SDA: u8 = 21;
pub const PIN_I2C_SCL: u8 = 22;
pub const PIN_MOSI: u8 = 23;
pub const PIN_MISO: u8 = 38;
pub const PIN_TOUCH_INT: u8 = 39;
/// The touch panel is taller than the display: rows 240..279 are the button strip.
pub const TOUCH_WIDTH: u16 = 320;
pub const TOUCH_HEIGHT: u16 = 280;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Revision { V10, V11, V13 }

/// Backlight luminance from the voltage of the rail that feeds the LED driver: it starts
/// conducting a little under 2.5 V and is full on at 3.3 V.
fn backlight(mv: u32) -> f64 { if mv < 2400 { 0.0 } else { (0.08 + 0.92 * (mv as f64 - 2400.0) / 900.0).clamp(0.0, 1.0) } }
fn motor(mv: u32) -> f64 { if mv == 0 { 0.0 } else { (mv as f64 / 3300.0).clamp(0.3, 1.0) } }

struct Axp192Wiring { pmic: Shared<Axp192> }
impl Wiring for Axp192Wiring {
    fn rails(&self, _: &Lines) -> Rails {
        let p = self.pmic.lock().unwrap();
        let (supplied, reset) = (p.ldo2_mv() >= 2500, p.gpio34_out(4) == Some(false));
        Rails { powered: p.powered, panel_power: supplied, card_power: supplied, panel_reset: reset, touch_reset: reset, backlight: backlight(p.dcdc3_mv()),
                outputs: vec![("led", p.gpio_low_fraction(1)), ("vibration", motor(p.ldo3_mv())), ("speaker", (p.powered && p.gpio_out(2) != Some(false)) as u8 as f64)] }
    }
    fn watched_pins(&self) -> u64 { 0 }
    fn load_ma(&self, r: &Rails) -> f64 {
        let boost = self.pmic.lock().unwrap().exten();
        75.0 + if r.backlight > 0.0 { 15.0 + 70.0 * r.backlight } else { 0.0 } + output(r, "vibration").ceil() * 80.0 + output(r, "speaker") * 8.0 + if boost { 10.0 } else { 0.0 }
    }
}

struct Axp2101Wiring { pmic: Shared<Axp2101>, monitor: Shared<Ina3221> }
impl Wiring for Axp2101Wiring {
    fn rails(&self, _: &Lines) -> Rails {
        let p = self.pmic.lock().unwrap();
        let (supplied, reset) = (p.ldo_mv(Ldo::Aldo4) >= 2500, !p.ldo_on(Ldo::Aldo2));
        Rails { powered: p.powered, panel_power: supplied, card_power: supplied, panel_reset: reset, touch_reset: reset, backlight: backlight(p.ldo_mv(Ldo::Bldo1)),
                outputs: vec![("led", p.powered as u8 as f64), ("vibration", motor(p.ldo_mv(Ldo::Dldo1))), ("speaker", p.ldo_on(Ldo::Aldo3) as u8 as f64)] }
    }
    fn watched_pins(&self) -> u64 { 0 }
    fn load_ma(&self, r: &Rails) -> f64 { 75.0 + if r.backlight > 0.0 { 15.0 + 70.0 * r.backlight } else { 0.0 } + output(r, "vibration").ceil() * 80.0 + output(r, "speaker") * 8.0 }
    /// The INA3221 watches the cell on its first channel and the 5 V input on its second.
    fn advance(&mut self, _now: u64, _rails: &Rails) {
        let st = self.pmic.lock().unwrap().status();
        let mut m = self.monitor.lock().unwrap();
        m.set_channel(0, st.battery_mv, st.charge_ma - st.discharge_ma, 10.0);
        m.set_channel(1, if st.usb || st.bus5v { 5000.0 } else { 0.0 }, if st.usb || st.bus5v { st.load_ma + st.charge_ma } else { 0.0 }, 10.0);
    }
}
fn output(r: &Rails, name: &str) -> f64 { r.outputs.iter().find(|o| o.0 == name).map_or(0.0, |o| o.1) }

fn info(revision: Revision) -> DeviceInfo {
    let (id, title, summary) = match revision {
        Revision::V10 => ("core2-v1.0", "M5Stack Core2 v1.0", "AXP192, MPU6886, FT6336U, BM8563, ILI9342C, microSD, I2S speaker, PDM microphone"),
        Revision::V11 => ("core2-v1.1", "M5Stack Core2 v1.1", "AXP2101 + INA3221, MPU6886, FT6336U, BM8563, ILI9342C, microSD, I2S speaker, PDM microphone"),
        Revision::V13 => ("core2-v1.3", "M5Stack Core2 v1.3", "AXP192, BMI270, FT6336U, BM8563, ILI9342C, microSD, I2S speaker, PDM microphone"),
    };
    let touch_key = |id, label, x: u16| KeyLook { id, label, kind: KeyKind::Touch, at: rect(6.6 + x as f32 * 40.8 / 320.0 - 1.2, 37.7, 2.4, 2.4), touch: Some((x, 262)) };
    DeviceInfo {
        id, title, summary,
        chip: ChipInfo { package: Package::D0wdq6, flash_mb: 16, psram_mb: 8 },
        look: Look {
            width: 54.0, height: 54.0, corner: 5.0, color: "#2b2d31",
            screen: rect(6.6, 5.5, 40.8, 30.6), pixels: (320, 240), touch: Some((TOUCH_WIDTH, TOUCH_HEIGHT)),
            keys: vec![touch_key("A", "A", 55), touch_key("B", "B", 160), touch_key("C", "C", 265),
                       KeyLook { id: "power", label: "PWR", kind: KeyKind::Push, at: rect(-1.0, 17.0, 1.6, 6.5), touch: None }],
            lamps: vec![LampLook { source: "led".into(), at: rect(2.2, 50.0, 1.4, 1.4), color: if revision == Revision::V11 { "#3b82f6" } else { "#4ade80" } }],
            label: "M5STACK · CORE2", label_at: (34.0, 50.2),
        },
        parts: vec!["power", "battery", "imu", "rtc", "sd", "touch", "speaker", "mic", "wifi"],
        panels: vec!["ILI9342C", "ILI9342E"],
        expansion: vec![(32, "Port A SDA"), (33, "Port A SCL"), (19, "M-Bus GPIO"), (27, "M-Bus GPIO"), (13, "M-Bus RXD2"), (14, "M-Bus TXD2"), (25, "M-Bus DAC"), (26, "M-Bus DAC"), (35, "M-Bus ADC"), (36, "M-Bus ADC")],
    }
}

pub fn board(revision: Revision) -> Board {
    let touch = shared(Ft6336u::new());
    let rtc = shared(Bm8563::new());
    let mut i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(0x38, &touch).chip(0x51, &rtc);
    let spi = SpiBus::new(PIN_SCLK, PIN_MOSI, Some(PIN_MISO)).panel(ILI9342C, PIN_LCD_CS, PIN_LCD_DC).card(PIN_SD_CS, Some(SdCard::formatted(64)));
    let board = match revision {
        Revision::V11 => {
            let (pmic, monitor) = (shared(Axp2101::new()), shared(Ina3221::new()));
            i2c = i2c.chip(0x34, &pmic).chip(0x40, &monitor);
            Board::new(info(revision), Axp2101Wiring { pmic: pmic.clone(), monitor }).with_pmic(&pmic)
        }
        _ => {
            let pmic = shared(Axp192::new());
            i2c = i2c.chip(0x34, &pmic);
            Board::new(info(revision), Axp192Wiring { pmic: pmic.clone() }).with_pmic(&pmic)
        }
    };
    let board = match revision {
        Revision::V13 => { let imu = shared(Bmi270::new()); i2c = i2c.chip(0x68, &imu); board.with_imu(&imu) }
        _ => { let imu = shared(Mpu6886::new()); i2c = i2c.chip(0x68, &imu); board.with_imu(&imu) }
    };
    board.with_i2c(i2c).with_spi(spi).with_rtc(&rtc).with_touch(&touch, Some(PIN_TOUCH_INT), TOUCH_WIDTH, TOUCH_HEIGHT).ready()
}

pub fn devices() -> Vec<Device> {
    let dev = |revision: Revision, aliases: &'static [&'static str], build: fn() -> Board| { let i = info(revision); Device { id: i.id, aliases, title: i.title, summary: i.summary, build } };
    vec![dev(Revision::V13, &["core2", "core2v13", "m5stack-core2"], || board(Revision::V13)),
         dev(Revision::V11, &["core2v11"], || board(Revision::V11)),
         dev(Revision::V10, &["core2v10", "core2-v1"], || board(Revision::V10))]
}

#[cfg(test)]
mod tests {
    use super::*;
    use esp_periph::i2c::I2cDevice;
    use esp_soc::board::{BoardModel, SpiPins, SpiTransfer};
    use esp_soc::json::parse_json;

    fn endpoint(b: &mut Board, addr: u8) -> Box<dyn I2cDevice> { b.i2c_devices().into_iter().find(|(bus, a, _)| *bus == 1 && *a == addr).unwrap().2 }
    fn i2c_write(b: &mut Board, addr: u8, reg: u8, v: u8) { let mut d = endpoint(b, addr); d.start(false); d.write(reg); d.write(v); d.stop(); b.advance_to(0); }
    fn i2c_read(b: &mut Board, addr: u8, reg: u8) -> u8 { let mut d = endpoint(b, addr); d.start(false); d.write(reg); d.start(true); let v = d.read(); d.stop(); v }
    fn lcd(b: &mut Board, dc: bool, bytes: &[u8]) -> Vec<u8> {
        b.gpio_changes(&[(PIN_LCD_DC, dc)]);
        let pins = SpiPins { sclk: 1 << PIN_SCLK, mosi: 1 << PIN_MOSI, miso: Some(PIN_MISO), cs: 1 << PIN_LCD_CS };
        b.spi_exchange(&SpiTransfer { host: 3, pins, pre: &[], pre_bits: 0, dummy_bits: 0, tx: bytes, tx_bits: bytes.len() * 8, rx_bits: 0, full_duplex: false })
    }
    fn command(b: &mut Board, text: &str) { b.host_command(&parse_json(text).unwrap()).unwrap(); }

    #[test]
    fn pixels_arrive_through_the_controller_and_reset_comes_from_the_pmic() {
        let mut b = board(Revision::V13);
        i2c_write(&mut b, 0x34, 0x95, 0x84);                  // AXP192 GPIO4: open-drain output
        i2c_write(&mut b, 0x34, 0x96, 0x02);                  // high: out of reset
        for (dc, bytes) in [(false, &[0x11u8][..]), (false, &[0x29]), (false, &[0x21]), (false, &[0x36]), (true, &[0x08]), (false, &[0x3a]), (true, &[0x55]),
                            (false, &[0x2a]), (true, &[0, 0, 0, 0]), (false, &[0x2b]), (true, &[0, 0, 0, 0]), (false, &[0x2c]), (true, &[0xf8, 0x00])] { lcd(&mut b, dc, bytes); }
        assert_eq!(b.display().unwrap().2[0], 0xf800);
        i2c_write(&mut b, 0x34, 0x96, 0x00);                  // into reset: the panel forgets it was on
        assert!(b.rails.panel_reset);
        assert_eq!(b.display().unwrap().2[0], 0);
    }

    #[test]
    fn touch_pulls_int_low_and_the_power_key_switches_the_board_off() {
        let mut b = board(Revision::V13);
        b.take_edges();
        b.touch(100, 262, true);
        assert!(b.take_edges().iter().any(|e| e.pin == PIN_TOUCH_INT && !e.level));
        assert_eq!(i2c_read(&mut b, 0x38, 0x02) & 0x0f, 1, "one finger");
        command(&mut b, r#"{"t":"key","name":"power","down":true}"#);
        b.advance_to(7 * board_kit::CYCLES_PER_SECOND);
        assert!(!b.powered());
        command(&mut b, r#"{"t":"key","name":"power","down":false}"#);
        command(&mut b, r#"{"t":"key","name":"power","down":true}"#);
        assert!(b.powered());
    }

    #[test]
    fn v1_1_has_the_other_power_chip_and_its_rails() {
        let mut b = board(Revision::V11);
        assert_eq!(i2c_read(&mut b, 0x34, 0x03), 0x4a);
        assert_eq!(i2c_read(&mut b, 0x40, 0xff), 0x32, "INA3221 die ID, high byte");
        assert!(b.rails.panel_reset && !b.rails.panel_power, "nothing is up until firmware enables the LDOs");
        i2c_write(&mut b, 0x34, 0x96, 28);
        i2c_write(&mut b, 0x34, 0x90, 0x1a);                  // BLDO1, ALDO4, ALDO2
        assert!(!b.rails.panel_reset && b.rails.panel_power);
        assert!((b.rails.backlight - 1.0).abs() < 1e-9);
        assert!(b.host_state().contains("\"chip\":\"AXP2101\""));
    }

    #[test]
    fn every_revision_describes_itself() {
        for d in devices() {
            let b = (d.build)();
            let info = parse_json(&b.host_info()).unwrap();
            assert_eq!(info.get("id").and_then(|j| j.as_str()), Some(d.id));
            assert!(parse_json(&format!("{{{}}}", b.host_state())).is_ok(), "{}", b.host_state());
        }
    }
}
