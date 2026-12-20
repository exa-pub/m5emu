//! What firmware sees of the T-Display-S3-Pro MVSR LoRa's wiring, built from its `device.toml`.
use esp_soc::board::BoardModel;

const PIN_MIC_EN: u8 = 3;
const PIN_AMP_EN: u8 = 41;

#[test]
fn the_audio_enables_have_opposite_senses() {
    let mut b = (lilygo::devices().into_iter().find(|d| d.id() == "t-display-s3-pro-mvsrlora").unwrap().build)();
    b.gpio_output_at(0, &[], 1 << PIN_MIC_EN | 1 << PIN_AMP_EN, 0);
    assert!(b.rails.audio_in_power && !b.rails.audio_out_power);
    b.gpio_output_at(0, &[], 1 << PIN_MIC_EN | 1 << PIN_AMP_EN, 1 << PIN_MIC_EN | 1 << PIN_AMP_EN);
    assert!(!b.rails.audio_in_power && b.rails.audio_out_power);
}
