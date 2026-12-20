//! What firmware sees of the ESP32-S3-ePaper-1.54, built from its `device.toml`: the e-paper's
//! and the amplifier's supplies are switched by P-MOSFETs whose gates are pulled up.
use board_kit::Board;
use esp_soc::board::BoardModel;

const PIN_EPD_POWER: u8 = 6;
const PIN_AUDIO_POWER: u8 = 42;
const PIN_PA: u8 = 46;

fn board() -> Board { (waveshare::devices().into_iter().find(|d| d.id() == "esp32-s3-epaper-1.54-v2").unwrap().build)() }

#[test]
fn the_panel_and_the_amplifier_have_switched_supplies() {
    let mut b = board();
    assert!(!b.rails.panel_power, "Q2's gate is pulled up: off while GPIO6 floats");
    b.gpio_output_at(0, &[], 1 << PIN_EPD_POWER | 1 << PIN_PA, 1 << PIN_PA);
    assert!(b.rails.panel_power);
    assert_eq!(b.rails.outputs[1], ("speaker", 0.0), "PAVCC off");
    b.gpio_output_at(0, &[], 1 << PIN_EPD_POWER | 1 << PIN_PA | 1 << PIN_AUDIO_POWER, 1 << PIN_PA);
    assert_eq!(b.rails.outputs[1], ("speaker", 1.0));
}
