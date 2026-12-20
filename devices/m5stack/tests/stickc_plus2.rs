//! What firmware sees of the StickC Plus2's wiring, built from its `device.toml`.
use board_kit::Board;
use esp_soc::board::BoardModel;

const PIN_BACKLIGHT: u8 = 27;
const PIN_LED: u8 = 19;

fn board() -> Board { (m5stack::devices().into_iter().find(|d| d.id() == "stickc-plus2").unwrap().build)() }

#[test]
fn the_backlight_and_the_led_follow_their_pins() {
    let mut b = board();
    b.gpio_output_at(0, &[], 1 << PIN_BACKLIGHT | 1 << PIN_LED, 1 << PIN_BACKLIGHT | 1 << PIN_LED);
    assert_eq!(b.rails.backlight, 1.0);
    assert!(b.host_state().contains("\"led\":1.000"));
}
