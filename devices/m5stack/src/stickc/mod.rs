//! M5StickC and M5StickC Plus: an ESP32-PICO-D4 (4 MB flash inside the package, no PSRAM), a
//! small IPS display on its own SPI pins, an AXP192, an MPU6886, a BM8563, an SPM1423 PDM
//! microphone, two keys, a red LED and an infrared LED. The Plus has the larger display
//! (ST7789V2, 135 × 240, against the ST7735S, 80 × 160) and a buzzer.
//!
//! | GPIO | wired to               | GPIO | wired to                         |
//! | ---- | ---------------------- | ---- | -------------------------------- |
//! | 0    | microphone clock       | 18   | LCD reset (low = reset)          |
//! | 2    | buzzer (Plus)          | 21   | I2C SDA                          |
//! | 5    | LCD CS                 | 22   | I2C SCL                          |
//! | 9    | infrared LED           | 23   | LCD D/C                          |
//! | 10   | red LED (low = lit)    | 34   | microphone data                  |
//! | 13   | LCD SCK                | 37   | key A, the large one (low = pressed) |
//! | 15   | LCD data (3-wire)      | 39   | key B, on the side               |
//!
//! AXP192: LDO2 = backlight, LDO3 = display supply, GPIO0 = microphone supply, EXTEN = 5 V out.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, Shared, SpiBus, Wiring};
use std::sync::OnceLock;
use chips::power::axp192::Axp192;
use chips::rtc::bm8563::Bm8563;
use chips::motion::mpu6886::Mpu6886;
use chips::display::{ST7735S_80X160, ST7789V2_135X240};

pub const PIN_BUZZER: u8 = 2;
pub const PIN_LCD_CS: u8 = 5;
pub const PIN_LED: u8 = 10;
pub const PIN_SCLK: u8 = 13;
pub const PIN_MOSI: u8 = 15;
pub const PIN_LCD_RESET: u8 = 18;
pub const PIN_I2C_SDA: u8 = 21;
pub const PIN_I2C_SCL: u8 = 22;
pub const PIN_LCD_DC: u8 = 23;
pub const PIN_KEY_A: u8 = 37;
pub const PIN_KEY_B: u8 = 39;
/// the SPM1423's PDM data
pub const PIN_MIC_DATA: u8 = 34;

#[derive(Clone, Copy, PartialEq, Eq, Debug, emu_snap::Snap)]
pub enum Model { StickC, Plus }

#[derive(emu_snap::Snap)]
struct StickWiring { pmic: Shared<Axp192> }
impl Wiring for StickWiring {
    fn rails(&self, lines: &Lines) -> Rails {
        let p = self.pmic.lock().unwrap();
        // the backlight LED starts to glow a little under 2.5 V on LDO2 and is full on at 3.0 V
        let mv = p.ldo2_mv() as f64;
        let backlight = if mv < 2400.0 { 0.0 } else { (0.08 + 0.92 * (mv - 2400.0) / 600.0).clamp(0.0, 1.0) };
        Rails { powered: p.powered, panel_power: p.ldo3_mv() >= 2500, panel_reset: lines.driven(PIN_LCD_RESET) == Some(false), backlight,
                outputs: vec![("led", 1.0 - lines.average(PIN_LED, 1.0))], ..Rails::default() }
    }
    fn watched_pins(&self) -> u64 { (1 << PIN_LCD_RESET) | (1 << PIN_LED) }
    fn load_ma(&self, r: &Rails) -> f64 { 45.0 + 25.0 * r.backlight }
}

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

fn id(model: Model) -> &'static str { match model { Model::Plus => "stickc-plus", Model::StickC => "stickc" } }

pub fn board(model: Model) -> Board {
    let plus = model == Model::Plus;
    let pmic = shared({ let mut p = Axp192::new(); p.capacity_mah = if plus { 120.0 } else { 95.0 }; p.set_level(0.8); p });
    let (imu, rtc) = (shared(Mpu6886::new()), shared(Bm8563::new()));
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(0x34, &pmic).chip(0x68, &imu).chip(0x51, &rtc);
    let spi = SpiBus::new(PIN_SCLK, PIN_MOSI, None).panel(if plus { ST7789V2_135X240 } else { ST7735S_80X160 }, PIN_LCD_CS, PIN_LCD_DC);
    let mut board = Board::new(family().device(id(model)), StickWiring { pmic: pmic.clone() }).with_pmic(&pmic).with_imu(&imu).with_rtc(&rtc).with_key("A", PIN_KEY_A).with_key("B", PIN_KEY_B);
    if plus { board = board.with_speaker(PIN_BUZZER); }
    board.with_i2c(i2c).with_spi(spi).with_microphone(PIN_MIC_DATA).ready()
}

pub fn devices() -> Vec<Device> {
    let dev = |model: Model, build: fn() -> Board| Device { info: family().device(id(model)), build: Box::new(build) };
    vec![dev(Model::Plus, || board(Model::Plus)), dev(Model::StickC, || board(Model::StickC))]
}

#[cfg(test)]
mod tests {
    use super::*;
    use esp_soc::board::BoardModel;
    use esp_soc::json::parse_json;

    #[test]
    fn the_panel_is_the_right_size_and_answers_its_id_on_the_data_pin() {
        let mut b = board(Model::Plus);
        let (w, h, _, _) = b.display().unwrap();
        assert_eq!((w, h), (135, 240));
        assert_eq!(board(Model::StickC).display().map(|d| (d.0, d.1)), Some((80, 160)));
        // RDDID bit-banged: the answer comes back as edges on the data pin itself
        b.gpio_changes(&[(PIN_LCD_CS, false), (PIN_LCD_DC, false)]);
        for i in 0..8 { b.gpio_changes(&[(PIN_SCLK, false), (PIN_MOSI, 0x04u8 & (0x80 >> i) != 0), (PIN_SCLK, true)]); }
        b.take_edges();
        b.gpio_changes(&[(PIN_LCD_DC, true), (PIN_SCLK, false), (PIN_SCLK, true)]);        // one dummy clock
        let mut id = 0u8;
        let mut level = b.take_edges().iter().rev().find(|e| e.pin == PIN_MOSI).is_some_and(|e| e.level);
        for _ in 0..8 {
            id = (id << 1) | level as u8;
            b.gpio_changes(&[(PIN_SCLK, false), (PIN_SCLK, true)]);
            if let Some(e) = b.take_edges().iter().rev().find(|e| e.pin == PIN_MOSI) { level = e.level; }
        }
        assert_eq!(id, 0x85);
    }

    #[test]
    fn the_led_is_lit_by_a_low_pin_and_the_backlight_by_ldo2() {
        let mut b = board(Model::Plus);
        assert!(b.rails.backlight > 0.9 && b.rails.panel_power);
        b.gpio_output_at(0, &[], 1 << PIN_LED, 0);
        assert!(b.host_state().contains("\"led\":1.000"));
        b.gpio_output_at(1, &[], 1 << PIN_LED, 1 << PIN_LED);
        assert!(b.host_state().contains("\"led\":0.000"));
    }

    #[test]
    fn both_models_describe_themselves() {
        board_kit::check_family(family(), &devices());
        for d in devices() {
            let b = (d.build)();
            assert_eq!(parse_json(&b.host_info()).unwrap().get("id").and_then(|j| j.as_str()), Some(d.id()));
            assert!(parse_json(&format!("{{{}}}", b.host_state())).is_ok());
            assert_eq!(b.speaker_pin().is_some(), d.id() == "stickc-plus");
        }
    }
}
