//! What firmware sees of the ESP32-S3-Korvo-2's wiring, built from its `device.toml`: the IO
//! expander selects, resets and lights the LCD, and takes the touch interrupt.
use board_kit::Board;
use esp_periph::i2c::I2cDevice;
use esp_soc::board::{BoardModel, SpiPins, SpiTransfer};

const PIN_MOSI: u8 = 0;
const PIN_SCLK: u8 = 1;
const PIN_LCD_DC: u8 = 2;
const IO_TOUCH_INT: u8 = 4;

fn board() -> Board { (espressif::devices().into_iter().find(|d| d.id() == "esp32-s3-korvo-2").unwrap().build)() }
fn endpoint(b: &mut Board, addr: u8) -> Box<dyn I2cDevice> { b.i2c_devices().into_iter().find(|(bus, a, _)| *bus == 0 && *a == addr).unwrap().2 }
fn wr(b: &mut Board, addr: u8, reg: u8, v: u8) { let mut d = endpoint(b, addr); d.start(false); d.write(reg); d.write(v); d.stop(); b.advance_to(0); }

/// xiaozhi's sequence: P0-P3 outputs, P0-P2 pulsed, P3 low (the LCD selected).
#[test]
fn the_expander_selects_resets_and_lights_the_lcd() {
    let mut b = board();
    assert!(!b.rails.panel_reset, "inputs at power-on: pulled up");
    wr(&mut b, 0x20, 0x03, 0xf0);                         // P0-P3 outputs (latches high)
    wr(&mut b, 0x20, 0x01, 0xf8);                         // P0-P2 low
    assert!(b.rails.panel_reset);
    wr(&mut b, 0x20, 0x01, 0xff);
    assert!(!b.rails.panel_reset);
    assert_eq!(b.rails.backlight, 1.0);
    wr(&mut b, 0x20, 0x01, 0xf7);                         // P3 low: the panel is selected
    let mut t = SpiTransfer { host: 3, pins: SpiPins { sclk: 1 << PIN_SCLK, mosi: 1 << PIN_MOSI, miso: None, cs: 0 },
                              pre: &[], pre_bits: 0, dummy_bits: 0, tx: &[0x29], tx_bits: 8, rx_bits: 0, full_duplex: false, cs_keep: false };
    b.gpio_output_at(0, &[(PIN_LCD_DC, false)], 1 << PIN_LCD_DC, 0);
    b.spi_exchange(&t);
    assert!(b.panel().unwrap().status().on, "DISPON reached the panel");
    t.tx = &[0x28];
    wr(&mut b, 0x20, 0x01, 0xff);                         // deselected
    b.spi_exchange(&t);
    assert!(b.panel().unwrap().status().on, "DISPOFF did not");
}

#[test]
fn the_touch_interrupt_reaches_the_expander() {
    let mut b = board();
    b.touch(100, 100, true);
    let mut d = endpoint(&mut b, 0x20); d.start(false); d.write(0x00); d.start(true); let v = d.read(); d.stop();
    assert_eq!(v & 1 << IO_TOUCH_INT, 0, "P4 low while a report waits");
}

#[test]
fn a_4g_dongle_sits_on_the_usb_pins() { assert!(board().usb.is_some()); }
