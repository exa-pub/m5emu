//! What firmware sees of the AtomS3R + Echo Base's wiring, built from its `device.toml`.
use board_kit::Board;
use esp_soc::board::BoardModel;

fn board() -> Board { (m5stack::devices().into_iter().find(|d| d.id() == "atoms3r-echo-base").unwrap().build)() }

#[test]
fn the_lp5562_w_channel_lights_the_backlight() {
    let mut b = board();
    let mut d = b.i2c_devices().into_iter().find(|(bus, a, _)| *bus == 0 && *a == 0x30).unwrap().2;
    for (r, v) in [(0x00, 0x40), (0x70, 0x00), (0x0e, 0xff)] { d.start(false); d.write(r); d.write(v); d.stop(); }
    b.advance_to(0);
    assert_eq!(b.rails.backlight, 1.0);
}
