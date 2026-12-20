//! What firmware sees of the T-CameraPlus-S3's wiring, built from its `device.toml`.
use board_kit::Board;
use esp_soc::board::BoardModel;

const PIN_BACKLIGHT: u8 = 46;

fn board(id: &str) -> Board { (lilygo::devices().into_iter().find(|d| d.id() == id).unwrap().build)() }

#[test]
fn the_backlight_and_the_panel_reset_follow_their_pins() {
    let mut b = board("t-cameraplus-s3");
    b.gpio_output_at(0, &[], 1 << 33 | 1 << PIN_BACKLIGHT, 0);
    assert!(b.rails.panel_reset);
    assert_eq!(b.rails.backlight, 0.0);
    b.gpio_output_at(0, &[], 1 << 33 | 1 << PIN_BACKLIGHT, 1 << 33 | 1 << PIN_BACKLIGHT);
    assert!(!b.rails.panel_reset);
}

/// On V1.2 GPIO 18 low enables the microphone and the amplifier.
#[test]
fn gpio18_low_enables_the_v1_2_audio() {
    let mut b = board("t-cameraplus-s3-v1.2");
    assert!(!b.rails.audio_out_power);
    b.gpio_output_at(0, &[], 1 << 18, 0);
    assert!(b.rails.audio_out_power && b.rails.audio_in_power);
}
