//! What firmware sees of the first Core's wiring, built from its `device.toml`: the display's
//! reset and backlight on pins, the reset line's level telling the IPS glass from the older one,
//! the keys and the IP5306's side key, the LED bars.
use board_kit::Board;
use esp_soc::board::BoardModel;
use esp_soc::json::parse_json;

const PIN_LEDS: u8 = 15;
const PIN_BACKLIGHT: u8 = 32;
const PIN_LCD_RESET: u8 = 33;
const PIN_KEY_C: u8 = 37;
const PIN_KEY_B: u8 = 38;
const PIN_KEY_A: u8 = 39;

fn board(id: &str) -> Board { (m5stack::devices().into_iter().find(|d| d.id() == id).unwrap().build)() }
fn command(b: &mut Board, text: &str) { b.host_command(&parse_json(text).unwrap()).unwrap(); }

#[test]
fn the_display_is_reset_and_lit_by_pins() {
    let mut b = board("core-basic");
    assert_eq!(b.rails.backlight, 0.0);
    b.gpio_output_at(0, &[], 1 << PIN_LCD_RESET, 0);
    assert!(b.rails.panel_reset);
    b.gpio_output_at(1, &[], (1 << PIN_LCD_RESET) | (1 << PIN_BACKLIGHT), (1 << PIN_LCD_RESET) | (1 << PIN_BACKLIGHT));
    assert!(!b.rails.panel_reset);
    assert_eq!(b.rails.backlight, 1.0);
    b.pwm_changed(PIN_BACKLIGHT, Some((44_100.0, 0.25)));
    assert_eq!(b.rails.backlight, 0.25);
}

/// The IPS glass pulls the undriven reset line up; with the older TN glass it reads low.
#[test]
fn the_reset_line_tells_the_glass() {
    let mut b = board("core-basic");
    assert!(b.input_levels().contains(&(PIN_LCD_RESET, true)));
    command(&mut b, r#"{"t":"lcd","variant":"ILI9342C-TN"}"#);
    assert!(b.input_levels().contains(&(PIN_LCD_RESET, false)));
}

#[test]
fn keys_pull_their_pins_low_and_the_side_key_is_the_power_chip() {
    let mut b = board("fire");
    assert!(b.input_levels().contains(&(PIN_KEY_A, true)));
    command(&mut b, r#"{"t":"key","name":"B","down":true}"#);
    assert!(b.take_edges().iter().any(|e| e.pin == PIN_KEY_B && !e.level));
    assert_eq!(b.named_pin("c"), Some(PIN_KEY_C));
    // unplugged, two clicks of the side key switch the board off
    command(&mut b, r#"{"t":"power","usb":false}"#);
    for down in [true, false, true, false] { command(&mut b, &format!(r#"{{"t":"key","name":"power","down":{down}}}"#)); }
    assert!(!b.powered());
}

#[test]
fn the_led_bars_take_a_frame_from_their_pin() {
    let mut b = board("m5go");
    let mut bits = vec![false; 24 * 10];
    for bit in &mut bits[8..16] { *bit = true; }                // LED 0: red FFh
    b.rmt_frame(PIN_LEDS, &bits);
    assert!(b.host_state().contains("\"leds\":{\"side\":[[255,0,0],[0,0,0]"), "{}", b.host_state());
    assert!(board("core-basic").strips.is_empty());
}
