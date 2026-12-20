//! Wireless-Tag WTP4C5MP07S: a WT0132P4-A1 core board (ESP32-P4, 16 MB flash, 32 MB PSRAM) under a
//! 7" 1024 × 600 EK79007 panel on MIPI-DSI, a GT911 touch and an ES8311 codec on I2C, and an
//! ESP32-C5 Wi-Fi co-processor on SDIO slot 1 that runs the vendor's ESP-Hosted slave image
//! (`--coprocessor`, the `c5-slave.network_adapter` merged image of their firmware list).
//! Pins: the P4 image's own log says SDIO and the co-processor's reset pin; the I2C pins are the
//! P4 boards' usual 7/8 — a guess until the vendor's BSP is read. The backlight is taken as on.
use board_kit::{shared, Board, Device, Family, I2cBus, Lines, Rails, TouchMount, Wiring};
use chips::audio::es8311::{self, Es8311};
use chips::display::{ek79007::EK79007, Panel};
use chips::touch::gt911::{self, Gt911, Gt911At, Variant};
use esp_soc::coproc::CoprocessorWiring;
use std::sync::OnceLock;

pub const PIN_BOOT: u8 = 35;
pub const PIN_C5_ENABLE: u8 = 54;
pub const PIN_I2C_SDA: u8 = 7;
pub const PIN_I2C_SCL: u8 = 8;

pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

#[derive(emu_snap::Snap)]
struct Wt07Wiring;
impl Wiring for Wt07Wiring {
    fn rails(&self, _: &Lines) -> Rails { Rails { powered: true, panel_power: true, backlight: 1.0, ..Rails::default() } }
    fn watched_pins(&self) -> u64 { 0 }
    fn load_ma(&self, _: &Rails) -> f64 { 300.0 }
}

pub fn board() -> Board {
    let panel = shared(Panel::new(EK79007));
    let touch = shared(Gt911::new(Variant::Gt911, 1024, 600));
    let codec = shared(Es8311::new());
    let i2c = I2cBus::new(PIN_I2C_SDA, PIN_I2C_SCL).chip(gt911::ADDRESS, &shared(Gt911At::new(&touch, gt911::ADDRESS)))
        .chip(gt911::ADDRESS_BACKUP, &shared(Gt911At::new(&touch, gt911::ADDRESS_BACKUP))).chip(es8311::address(false), &codec);
    Board::new(family().device("wtp4c5mp07s"), Wt07Wiring).with_display(&panel).with_touch(&touch, None, 1024, 600)
        // the touch panel reports both axes reversed against the glass: the vendor image mirrors
        // both (it also sends MADCTL 03h, which the EK79007 in video mode ignores), and only then do
        // taps land on what they point at
        .touch_mounted(TouchMount { swap_xy: false, mirror_x: true, mirror_y: true })
        .with_i2c(i2c).with_key("boot", PIN_BOOT)
        .with_coprocessor(CoprocessorWiring { soc: "esp32c5", enable_pin: PIN_C5_ENABLE, sdio_slot: 1, flash_mb: 4 })
        .ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("wtp4c5mp07s"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
