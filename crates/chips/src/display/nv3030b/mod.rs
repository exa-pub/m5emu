//! NV3030B: a TFT controller with the MIPI DCS command set (the model is `dcs::Panel`): CASET,
//! RASET, RAMWR, MADCTL (MY, MX, MV, BGR), COLMOD, INVON/INVOFF, SLPOUT, DISPON, TEON. Its vendor
//! registers — the power, timing and gamma tables between the FDh 06h 08h unlock and the
//! FDh FAh FCh lock that xiaozhi's `wk-esp32s3-dev/esp_lcd_nv3030b.c` and the Assistant Core
//! boards' `assistantcore_board.cc` send — are accepted and ignored.
//!
//! Stub, from drivers only (no datasheet is published): the RAM is taken to be 240 × 320, the
//! size `esp_lcd_nv3030b.c`'s board drives (`CONFIG_LCD_NV3030B_240X320`) and the one the
//! Assistant Core boards' landscape glasses fit (284 columns at gap 36, 296 at gap 24: both end
//! at row 320 of the RAM as the firmware addresses it); RDDID's answer is unknown (no driver reads it) and taken as zero.
use super::PanelSpec;

pub const NV3030B: PanelSpec = PanelSpec::dcs("NV3030B", 240, 320, [0x00, 0x00, 0x00]);

pub const SPECS: &[PanelSpec] = &[NV3030B];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::display::{dcs::Panel, test_util::*};

    #[test]
    fn assistant_core_bringup_and_a_pixel() {
        // assistantcore-1.83-2mic: esp_lcd's ST7789 init, then the board's table (FDh unlock,
        // vendor registers, FDh lock, COLMOD 55h, TEON, INVON), SLPOUT, DISPON
        let table: &[(u8, &[u8])] = &[(0x36, &[0x00]), (0xfd, &[0x06, 0x08]), (0x61, &[0x07, 0x04]), (0x62, &[0x00, 0x44, 0x45]),
            (0xb6, &[0x04, 0x01, 0x9f, 0x00, 0x02]), (0xe0, &[0x05, 0x06, 0x0a, 0x0c, 0x0b, 0x0b, 0x13, 0x19]), (0xfd, &[0xfa, 0xfc]),
            (0x3a, &[0x55]), (0x35, &[0x00]), (0x21, &[]), (0x11, &[])];
        let mut p = Panel::new(NV3030B);
        esp_lcd_bringup(&mut p, Wire::Spi4, true, 0x00, 0x55, table, true);
        // landscape (MV), the 284-column glass at gap 36: its first pixel is RAM row 36
        send(&mut p, Wire::Spi4, 0x36, &[0x20]);
        draw_bitmap(&mut p, Wire::Spi4, (36, 0), (0, 1), (0, 1), &[0xf8, 0x00]);
        let f = p.frame();
        assert_eq!(f.len(), 240 * 320);
        assert_ne!(f[36 * 240], f[0], "column 36 of the landscape window is RAM row 36");
        assert_eq!(f[35 * 240], f[0]);
    }
}
