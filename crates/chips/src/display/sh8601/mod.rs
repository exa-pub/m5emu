//! Sino Wealth SH8601: a 480 × 480 AMOLED driver ("480x480 AMOLED Display Driver IC", datasheet
//! V0.0) with the MIPI DCS command set on quad SPI (the model is `dcs::Panel`): opcode 02h for
//! commands, 32h for pixels, 03h to read (esp-iot-solution esp_lcd_sh8601.c L23-25). WRDISBV
//! (51h) resets to 0FFh of a 10-bit range per the datasheet; drivers write one byte and expect
//! FFh to be full brightness, so the model reads it as 8 bits, FFh after reset (a guess about
//! the second parameter). MADCTL has only MX and BGR (datasheet, 36h). RDDID is not known: it reads 00h (a guess).
use super::{Interface, PanelSpec};

pub const SH8601: PanelSpec = PanelSpec { interface: Interface::Qspi, emissive: true, madctl_mask: 0x48, brightness_reset: 0xff, ..PanelSpec::dcs("SH8601", 480, 480, [0, 0, 0]) };
/// The Waveshare ESP32-S3-Touch-AMOLED-1.8 (V1) glass; its offset in the RAM is a guess.
pub const SH8601_368X448: PanelSpec = SH8601.glass("SH8601-368x448", 368, 448, 0, 0);

pub const SPECS: &[PanelSpec] = &[SH8601, SH8601_368X448];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::display::{dcs::Panel, test_util::*};

    #[test]
    fn esp_iot_solution_bringup_over_qspi() {
        // esp_lcd_sh8601.c panel_sh8601_init: MADCTL, COLMOD, the table at L195; the
        // application wakes the panel and switches it on
        let table: &[(u8, &[u8])] = &[(0x44, &[0x00, 0xc8]), (0x35, &[]), (0x53, &[0x20])];
        let mut p = Panel::new(SH8601_368X448);
        esp_lcd_bringup(&mut p, Wire::Qspi, true, 0x00, 0x55, table, false);
        draw_bitmap(&mut p, Wire::Qspi, (0, 0), (367, 368), (447, 448), &[0x07, 0xe0]);
        assert_eq!(p.frame()[368 * 448 - 1], 0x07e0, "full brightness without a WRDISBV");
    }
}
