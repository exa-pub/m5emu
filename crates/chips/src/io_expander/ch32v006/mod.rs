//! CH32V006: a WCH CH32V006 running Waveshare's I/O-expander firmware, the CH32V003 model
//! (`io_expander::ch32v003`). Waveshare's boards with it (the ESP32-C5-Touch-LCD-3.5's schematic
//! names a CH32V006K8U7) are driven with the same `custom_io_expander_ch32v003` component at the
//! same address by Waveshare's factory firmware and by xiaozhi, so the register map is taken to be
//! the same (a guess: the firmware on the part is not published).
pub use super::ch32v003::{Ch32v003, ADDRESS};

pub fn new() -> Ch32v003 { Ch32v003::new() }

#[cfg(test)]
mod tests {
    use super::*;
    use crate::io_expander::IoExpander;
    use esp_periph::i2c::I2cDevice;
    fn write(c: &mut Ch32v003, bytes: &[u8]) { c.start(false); for &b in bytes { c.write(b); } c.stop(); }

    #[test]
    fn xiaozhi_c5_lcd_3_5_resets_amplifier_and_power_key() {
        // xiaozhi esp32-c5-touch-lcd-3.5: EXIO0, EXIO1 and EXIO5 outputs, EXIO6 an input (the PWR key)
        let mut c = new();
        write(&mut c, &[0x02, 0b0010_0011]);
        write(&mut c, &[0x03, 0b0000_0011]);
        assert_eq!((c.output(0), c.output(1), c.output(5), c.output(6)), (Some(true), Some(true), Some(false), None));
        c.set_input(6, false);
        write(&mut c, &[0x04]);
        c.start(true);
        assert_eq!(c.read() & 0x40, 0);
        c.stop();
        assert_eq!(ADDRESS, 0x24);
    }
}
