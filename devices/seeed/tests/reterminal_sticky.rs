//! What firmware sees of the reTerminal Sticky's wiring, built from its `device.toml`.
use esp_soc::board::BoardModel;

const PIN_EPD_EN: u8 = 47;

#[test]
fn the_epaper_is_powered_by_gpio47() {
    let mut b = (seeed::devices().into_iter().find(|d| d.id() == "reterminal-sticky").unwrap().build)();
    assert!(!b.rails.panel_power);
    b.gpio_output_at(0, &[], 1 << PIN_EPD_EN, 1 << PIN_EPD_EN);
    assert!(b.rails.panel_power);
}
