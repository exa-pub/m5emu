//! What firmware sees of the StickS3's wiring, built from its `device.toml`: the M5PM1's G2 and
//! G3 switch the supply and the amplifier.
use board_kit::Board;
use esp_soc::board::BoardModel;

fn endpoint(b: &mut Board, addr: u8) -> Box<dyn esp_periph::i2c::I2cDevice> { b.i2c_devices().into_iter().find(|(bus, a, _)| *bus == 0 && *a == addr).unwrap().2 }
fn wr(b: &mut Board, reg: u8, v: u8) { let mut d = endpoint(b, 0x6e); d.start(false); d.write(reg); d.write(v); d.stop(); b.advance_to(0); }

#[test]
fn the_pm1_switches_the_amplifier() {
    let mut b = (m5stack::devices().into_iter().find(|d| d.id() == "sticks3").unwrap().build)();
    assert_eq!(b.rails.outputs[0], ("speaker", 0.0));
    wr(&mut b, 0x10, 0b1100);                             // G2, G3 outputs
    wr(&mut b, 0x11, 0b1100);                             // driven high
    assert_eq!(b.rails.outputs[0], ("speaker", 1.0));
    wr(&mut b, 0x11, 0b0000);
    assert!(!b.rails.panel_power, "G2 low cuts the LCD supply");
}
