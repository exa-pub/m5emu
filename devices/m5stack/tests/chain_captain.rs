//! What firmware sees of the Chain Captain's wiring, built from its `device.toml`.
use board_kit::Board;
use esp_soc::board::BoardModel;

fn board() -> Board { (m5stack::devices().into_iter().find(|d| d.id() == "chain-captain").unwrap().build)() }

#[test]
fn the_expander_lights_the_backlight() {
    let mut b = board();
    let mut d = b.i2c_devices().into_iter().find(|(bus, a, _)| *bus == 0 && *a == 0x4f).unwrap().2;
    // setPwmDuty(CH3, 100 %): duty 0x0FFF with EN
    d.start(false); d.write(0x1f); d.write(0xff); d.write(0x8f); d.stop();
    b.advance_to(0);
    assert_eq!(b.rails.backlight, 1.0);
}
