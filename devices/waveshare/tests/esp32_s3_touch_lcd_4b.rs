//! What firmware sees of the ESP32-S3-Touch-LCD-4B's wiring, built from its `device.toml`: the
//! ST7701S's setup SPI bit-banged through the TCA9554.
use board_kit::Board;
use esp_soc::board::BoardModel;

fn board() -> Board { (waveshare::devices().into_iter().find(|d| d.id() == "esp32-s3-touch-lcd-4b").unwrap().build)() }
fn expander(b: &mut Board, out: u8) {
    let mut d = b.i2c_devices().into_iter().find(|(bus, a, _)| *bus == 0 && *a == 0x20).unwrap().2;
    d.start(false); d.write(0x01); d.write(out); d.stop();
    b.advance_to(0);
}

/// esp_lcd's 3-wire panel IO through the expander: CS low, nine bits a word with D/C first, SDA
/// set while SCL is low and taken on its rising edge, CS high.
#[test]
fn the_panel_takes_commands_bit_banged_through_the_expander() {
    let mut b = board();
    let mut d = b.i2c_devices().into_iter().find(|(bus, a, _)| *bus == 0 && *a == 0x20).unwrap().2;
    d.start(false); d.write(0x03); d.write(0x50); d.stop();       // EXIO0..3, 5, 7 outputs
    let mut out = 0x80 | 0x01;                                        // LCD out of reset, CS high
    expander(&mut b, out);
    fn word(b: &mut Board, out: &mut u8, dc: bool, byte: u8) {
        let bits = (dc as u16) << 8 | byte as u16;
        for i in (0..9).rev() {
            let sda = bits >> i & 1 != 0;
            *out = (*out & !0x06) | if sda { 0x02 } else { 0 };
            expander(b, *out);
            *out |= 0x04;
            expander(b, *out);
        }
        *out &= !0x04;
        expander(b, *out);
    }
    out &= !0x01;
    expander(&mut b, out);                                            // CS low
    word(&mut b, &mut out, false, 0x11);                              // SLPOUT
    word(&mut b, &mut out, false, 0x29);                              // DISPON
    out |= 0x01;
    expander(&mut b, out);
    let st = b.panel().unwrap().status();
    assert!(st.on && !st.sleeping, "{st:?}");
}
