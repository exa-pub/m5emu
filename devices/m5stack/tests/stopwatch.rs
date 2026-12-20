//! What firmware sees of the StopWatch's wiring, built from its `device.toml`.
use board_kit::Board;
use esp_soc::board::BoardModel;

fn board() -> Board { (m5stack::devices().into_iter().find(|d| d.id() == "stopwatch").unwrap().build)() }
fn wr(b: &mut Board, reg: u8, v: u8) {
    let mut d = b.i2c_devices().into_iter().find(|(bus, a, _)| *bus == 0 && *a == 0x4f).unwrap().2;
    d.start(false); d.write(reg); d.write(v); d.stop(); b.advance_to(0);
}

#[test]
fn the_expander_powers_the_panel_and_the_amplifier() {
    let mut b = board();
    assert!(!b.rails.panel_power);
    wr(&mut b, 0x03, 0x94);                              // IO3, IO5, IO8 outputs
    wr(&mut b, 0x04, 0x02);                              // IO10 output
    wr(&mut b, 0x05, 0x94);
    wr(&mut b, 0x06, 0x02);
    assert!(b.rails.panel_power && !b.rails.panel_reset);
    assert_eq!(b.rails.outputs[0], ("speaker", 1.0));
    wr(&mut b, 0x05, 0x84);                              // IO5 low: the AMOLED's reset
    assert!(b.rails.panel_reset);
}
