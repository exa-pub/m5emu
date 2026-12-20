//! What firmware sees of the Paper's wiring, built from its `device.toml`: the IT8951 answers
//! (HRDY) only once GPIO23 supplies it.
use board_kit::Board;
use esp_soc::board::BoardModel;

const PIN_EPD_POWER: u8 = 23;
const PIN_HRDY: u8 = 27;

fn board() -> Board { (m5stack::devices().into_iter().find(|d| d.id() == "paper").unwrap().build)() }

#[test]
fn hrdy_is_low_until_the_epaper_is_supplied() {
    let mut b = board();
    assert!(b.input_levels().contains(&(PIN_HRDY, false)));
    b.gpio_output_at(0, &[], 1 << PIN_EPD_POWER, 1 << PIN_EPD_POWER);
    b.advance_to(240_000_000);
    assert!(b.input_levels().contains(&(PIN_HRDY, true)));
    let (w, h, _, _) = b.display().unwrap();
    assert_eq!((w, h), (540, 960));
}
