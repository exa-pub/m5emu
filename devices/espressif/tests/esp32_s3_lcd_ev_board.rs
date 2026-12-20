//! What firmware sees of the ESP32-S3-LCD-EV-Board's panel, built from its `device.toml`.
use board_kit::Board;
use esp_soc::board::BoardModel;

const IO_LCD_SCK: u8 = 2;
const IO_LCD_SDA: u8 = 3;

fn endpoint(b: &mut Board, addr: u8) -> Box<dyn esp_periph::i2c::I2cDevice> { b.i2c_devices().into_iter().find(|(bus, a, _)| *bus == 0 && *a == addr).unwrap().2 }
fn out(b: &mut Board, v: u8) { let mut d = endpoint(b, 0x20); d.start(false); d.write(0x01); d.write(v); d.stop(); b.advance_to(0); }

/// esp_lcd_panel_io_3wire_spi over the expander: CS low, nine bits per word on SDA with a rising
/// SCK each, CS high. SLPOUT and DISPON switch the panel on.
#[test]
fn the_panel_takes_commands_bit_banged_through_the_expander() {
    let mut b = (espressif::devices().into_iter().find(|d| d.id() == "esp32-s3-lcd-ev-board").unwrap().build)();
    { let mut d = endpoint(&mut b, 0x20); d.start(false); d.write(0x03); d.write(0xf0); d.stop(); }   // P0-P3 outputs
    out(&mut b, 0x0f);
    let word = |b: &mut Board, dc: bool, v: u8, base: u8| {
        for bit in std::iter::once(dc).chain((0..8).map(|i| v & (0x80 >> i) != 0)) {
            let sda = if bit { 1 << IO_LCD_SDA } else { 0 };
            out(b, base | sda);                                   // SCK low, data set
            out(b, base | sda | 1 << IO_LCD_SCK);                 // rising edge
        }
    };
    for c in [0x11, 0x29] {
        out(&mut b, 0x0d);                                        // CS low (P1), SCK high
        word(&mut b, false, c, 0x01);
        out(&mut b, 0x0f);                                        // CS high
    }
    let p = b.panel().unwrap();
    assert!(p.status().on && !p.status().sleeping);
}
