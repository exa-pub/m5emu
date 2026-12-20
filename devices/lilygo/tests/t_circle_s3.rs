//! What firmware sees of the T-Circle-S3's wiring, built from its `device.toml`.
use esp_soc::board::BoardModel;

const PIN_AMP_SD: u8 = 45;

#[test]
fn sd_mode_high_switches_the_amplifier_on() {
    let mut b = (lilygo::devices().into_iter().find(|d| d.id() == "t-circle-s3").unwrap().build)();
    assert!(!b.rails.audio_out_power);
    b.gpio_output_at(0, &[], 1 << PIN_AMP_SD, 1 << PIN_AMP_SD);
    assert!(b.rails.audio_out_power);
}
