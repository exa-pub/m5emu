//! What firmware sees of the Spotpear TV's wiring, built from its `device.toml`.
use board_kit::Board;
use esp_periph::i2c::I2cDevice;
use esp_soc::board::BoardModel;

fn board() -> Board { (spotpear::devices().into_iter().find(|d| d.id() == "spotpear-tv").unwrap().build)() }

/// The factory firmware probes both of the GT911's addresses and then drives the default one.
#[test]
fn the_gt911_answers_at_0x5d() {
    let mut b = board();
    let mut at = |addr: u8| { let mut d = b.i2c_devices().into_iter().find(|(bus, a, _)| *bus == 0 && *a == addr).unwrap().2; let ok = d.start(false); d.stop(); ok };
    assert!(at(0x5d));
    assert!(!at(0x14));
}
