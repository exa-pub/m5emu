//! What firmware sees of the StackChan's wiring, built from its `device.toml`.
use board_kit::Board;
use esp_soc::board::BoardModel;

const BASE_ADDRESS: u8 = 0x6f;

fn board() -> Board { (m5stack::devices().into_iter().find(|d| d.id() == "stackchan").unwrap().build)() }

#[test]
fn the_base_powers_the_servos() {
    let mut b = board();
    let mut d = b.i2c_devices().into_iter().find(|(bus, a, _)| *bus == 0 && *a == BASE_ADDRESS).unwrap().2;
    for (r, v) in [(0x03, 0x01), (0x05, 0x01)] { d.start(false); d.write(r); d.write(v); d.stop(); }
    b.advance_to(0);
    assert!(b.rails.outputs.contains(&("servo power", 1.0)));
}
