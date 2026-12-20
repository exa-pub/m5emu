//! GalaxyCore GC9309NA: a TFT controller with the MIPI DCS command set (the model is
//! `dcs::Panel`): CASET, RASET, RAMWR, MADCTL, COLMOD, INVON/INVOFF, SLPOUT, DISPON. Its vendor
//! registers, opened with FEh / EFh as on the GC9A01, are accepted and ignored. COLMOD 05h is the
//! DBI field alone, 16 bits per pixel (xiaozhi `jiuchuan-s3/esp_lcd_panel_gc9301.c` L224-226).
//!
//! Stub, from that one driver (no datasheet is published): the RAM is taken to be the 240 × 296
//! window the driver's init table opens (CASET 0..EFh, RASET 0..127h, L247-248); RDDID's answer is
//! unknown (no driver reads it) and taken as zero.
use super::PanelSpec;

pub const GC9309NA: PanelSpec = PanelSpec::dcs("GC9309NA", 240, 296, [0x00, 0x00, 0x00]);

pub const SPECS: &[PanelSpec] = &[GC9309NA];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::display::{dcs::Panel, test_util::*};

    #[test]
    fn xiaozhi_bringup_and_a_pixel() {
        // jiuchuan-s3 panel_gc9309na_init: the unlock, part of the vendor table, COLMOD 05h,
        // MADCTL 48h, the window, SLPOUT, DISPON; then INVOFF from the board
        let mut p = Panel::new(GC9309NA);
        for (c, params) in [(0xfe, &[][..]), (0xef, &[]), (0x80, &[0xc0]), (0x3a, &[0x05]), (0x36, &[0x48]), (0x2a, &[0x00, 0x00, 0x00, 0xef]),
                            (0x2b, &[0x00, 0x00, 0x01, 0x27]), (0x11, &[]), (0xfe, &[]), (0xee, &[]), (0x29, &[]), (0x20, &[])] {
            send(&mut p, Wire::Spi4, c, params);
        }
        draw_bitmap(&mut p, Wire::Spi4, (0, 0), (0, 1), (295, 296), &[0xf8, 0x00]);
        let f = p.frame();
        assert_eq!(f.len(), 240 * 296);
        assert!(f.iter().any(|&px| px != 0), "the pixel landed");
    }
}
