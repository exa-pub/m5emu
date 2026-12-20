//! What firmware sees of the T-Display-P4's wiring, built from its `device.toml`: the XL9535
//! drives the ESP32-C6's enable and the touch reset; the BQ27220 gauges the cell but switches
//! nothing, so it is not the board's power chip.
use board_kit::Board;
use esp_periph::i2c::I2cDevice;
use esp_soc::board::BoardModel;

const TOUCH: u8 = 0x68;

fn board() -> Board { (lilygo::devices().into_iter().find(|d| d.id() == "t-display-p4").unwrap().build)() }
fn endpoint(b: &mut Board, addr: u8) -> Box<dyn I2cDevice> { b.i2c_devices().into_iter().find(|(bus, a, _)| *bus == 0 && *a == addr).unwrap().2 }
fn wr(b: &mut Board, addr: u8, bytes: &[u8]) -> bool {
    let mut d = endpoint(b, addr);
    let ack = d.start(false);
    for &x in bytes { d.write(x); }
    d.stop();
    b.advance_to(0);
    ack
}

/// LILYGO's `InitXl9535` and `InitHi8561Touch`: IO14 latched low then made an output holds the
/// C6 off; IO3 pulsed low resets the touch half, which NACKs meanwhile.
#[test]
fn the_expander_drives_the_c6_enable_and_the_touch_reset() {
    let mut b = board();
    assert_eq!(b.coprocessor_enable(), Some(true), "pulled up while IO14 is an input");
    wr(&mut b, 0x20, &[0x03, 0xbf]);                 // output port 1: IO14 low
    wr(&mut b, 0x20, &[0x07, 0xbf]);                 // configuration port 1: IO14 an output
    assert_eq!(b.coprocessor_enable(), Some(false));
    wr(&mut b, 0x20, &[0x03, 0xff]);
    assert_eq!(b.coprocessor_enable(), Some(true));
    wr(&mut b, 0x20, &[0x02, 0xf7]);                 // output port 0: IO3 low
    wr(&mut b, 0x20, &[0x06, 0xf7]);                 // IO3 an output
    assert!(b.rails.touch_reset);
    assert!(!wr(&mut b, TOUCH, &[0xf3]), "the touch half is in reset");
    wr(&mut b, 0x20, &[0x02, 0xff]);
    assert!(!b.rails.touch_reset);
    assert!(wr(&mut b, TOUCH, &[0xf3]));
}

#[test]
fn the_gauge_answers_but_powers_nothing() {
    let mut b = board();
    assert!(b.pmic.is_none());
    assert!(wr(&mut b, 0x55, &[0x00]), "the BQ27220 answers at 0x55");
}
