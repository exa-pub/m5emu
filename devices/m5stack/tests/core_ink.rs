//! What firmware sees of the Core Ink's wiring, built from its `device.toml`.
use board_kit::Board;
use esp_soc::board::BoardModel;

const PIN_LED: u8 = 10;

fn board() -> Board { (m5stack::devices().into_iter().find(|d| d.id() == "core-ink").unwrap().build)() }

#[test]
fn the_led_is_lit_by_a_low_pin() {
    let mut b = board();
    b.gpio_output_at(0, &[], 1 << PIN_LED, 0);
    assert!(b.host_state().contains("\"led\":1.000"));
    b.gpio_output_at(1, &[], 1 << PIN_LED, 1 << PIN_LED);
    assert!(b.host_state().contains("\"led\":0.000"));
}
