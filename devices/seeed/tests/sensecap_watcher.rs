//! What firmware sees of the SenseCAP Watcher's wiring, built from its `device.toml`: the
//! TCA9555 switches the LCD's supply.
use board_kit::Board;
use esp_soc::board::BoardModel;

fn board() -> Board { (seeed::devices().into_iter().find(|d| d.id() == "sensecap-watcher").unwrap().build)() }

#[test]
fn the_expander_powers_the_lcd() {
    let mut b = board();
    assert!(!b.rails.panel_power);
    let mut io = b.i2c_devices().into_iter().find(|(bus, a, _)| *bus == 0 && *a == 0x21).unwrap().2;
    // configuration port 1 all outputs, output port 1 with P1.1 high (esp_io_expander_tca95xx_16bit)
    for (r, v) in [(0x07u8, 0x00u8), (0x03, 0x02)] { io.start(false); io.write(r); io.write(v); io.stop(); }
    b.advance_to(240_000_000);
    assert!(b.rails.panel_power);
}
