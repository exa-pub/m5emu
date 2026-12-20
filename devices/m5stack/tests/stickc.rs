//! What firmware sees of the M5StickC's and StickC Plus's wiring, built from their `device.toml`.
use board_kit::Board;
use esp_soc::board::BoardModel;

const PIN_LCD_CS: u8 = 5;
const PIN_LED: u8 = 10;
const PIN_SCLK: u8 = 13;
const PIN_MOSI: u8 = 15;
const PIN_LCD_DC: u8 = 23;

fn board(id: &str) -> Board { (m5stack::devices().into_iter().find(|d| d.id() == id).unwrap().build)() }

#[test]
fn the_panel_is_the_right_size_and_answers_its_id_on_the_data_pin() {
    let mut b = board("stickc-plus");
    let (w, h, _, _) = b.display().unwrap();
    assert_eq!((w, h), (135, 240));
    assert_eq!(board("stickc").display().map(|d| (d.0, d.1)), Some((80, 160)));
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
    let mut b = board("stickc-plus");
    assert!(b.rails.backlight > 0.9 && b.rails.panel_power);
    b.gpio_output_at(0, &[], 1 << PIN_LED, 0);
    assert!(b.host_state().contains("\"led\":1.000"));
    b.gpio_output_at(1, &[], 1 << PIN_LED, 1 << PIN_LED);
    assert!(b.host_state().contains("\"led\":0.000"));
}
