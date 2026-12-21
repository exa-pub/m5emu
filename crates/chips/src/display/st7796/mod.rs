//! Sitronix ST7796 (ST7796S, ST7796U): 320 × 480 of display RAM with the MIPI DCS command set
//! (the model is `dcs::Panel`; RAM size from LovyanGFX Panel_ST7796.hpp L32 and Arduino_GFX
//! Arduino_ST7796.h L6). Its vendor registers are unlocked with F0h C3h / 96h and locked again
//! with 3Ch / 69h (esp-bsp esp_lcd_st7796_general.c L196-209); they are kept and not modelled.
//! The RDDID answer is not known from the sources checked: it reads 00h (a guess).
use super::PanelSpec;

/// Its Display Function Control (B6h) mirrors the scan: Arduino_GFX's init sends 80h 22h 3Bh
/// (SS set) and draws with MADCTL.MX clear, esp_lcd's sends 80h 02h 3Bh and mirrors with MX.
pub const ST7796: PanelSpec = PanelSpec { dfc_scan: true, ramrd_16: true, ..PanelSpec::dcs("ST7796", 320, 480, [0x00, 0x00, 0x00]) };
/// 222 × 480 of the RAM from column 49, BGR IPS glass: the LILYGO T-Display-S3-Pro's driver
/// sets that gap, mirrors X and inverts (xiaozhi lilygo/t-display-s3-pro-mvsrlora/
/// lilygo-t-display-s3-pro-mvsrlora.cc L195-203); mirrored, columns 49..270 are still the ones shown.
pub const ST7796_222X480: PanelSpec = PanelSpec { bgr_glass: true, ips: true, ..ST7796.glass("ST7796U-222x480", 222, 480, 49, 0) };

pub const SPECS: &[PanelSpec] = &[ST7796, ST7796_222X480];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::display::{dcs::Panel, test_util::*};

    #[test]
    fn esp_bsp_bringup_draws() {
        // esp_lcd_st7796_general.c panel_st7796_init: SLPOUT, MADCTL, COLMOD, then the table at L196
        let table: &[(u8, &[u8])] = &[(0xf0, &[0xc3]), (0xf0, &[0x96]), (0xb4, &[0x01]), (0xb7, &[0xc6]), (0xe8, &[0x40, 0x8a, 0x00, 0x00, 0x29, 0x19, 0xa5, 0x33]), (0xc1, &[0x06]), (0xc2, &[0xa7]), (0xc5, &[0x18]), (0xe0, &[0xf0, 0x09, 0x0b, 0x06, 0x04, 0x15, 0x2f, 0x54, 0x42, 0x3c, 0x17, 0x14, 0x18, 0x1b]), (0xe1, &[0xf0, 0x09, 0x0b, 0x06, 0x04, 0x03, 0x2d, 0x43, 0x42, 0x3b, 0x16, 0x14, 0x17, 0x1b]), (0xf0, &[0x3c]), (0xf0, &[0x69])];
        let mut p = Panel::new(ST7796);
        esp_lcd_bringup(&mut p, Wire::Spi4, true, 0x48, 0x55, table, false);
        // MADCTL 48h = MX | BGR: column 0 of the window is the last column of the RAM
        draw_bitmap(&mut p, Wire::Spi4, (0, 0), (0, 2), (5, 6), &[0x00, 0x1f, 0xf8, 0x00]);
        let f = p.frame();
        assert_eq!((f[5 * 320 + 319], f[5 * 320 + 318]), (0xf800, 0x001f), "BGR set on RGB glass swaps red and blue");
        assert!(!p.sleeping && p.on);
    }

    /// Arduino_GFX's B6h (SS set) with MADCTL.MX clear shows what esp_lcd's B6h (SS clear) with
    /// MX set shows: the two drivers' pictures agree on the T-Display-S3-Pro's glass.
    #[test]
    fn display_function_control_mirrors_the_sources() {
        use crate::display::test_util::*;
        let draw = |b6: u8, madctl: u8| {
            let mut p = Panel::new(ST7796);
            for (c, d) in [(0x11u8, &[][..]), (0x29, &[]), (0x3a, &[0x55]), (0xb6, &[0x80, b6, 0x3b]), (0x36, &[madctl])] { cmd(&mut p, c, d); }
            draw_bitmap(&mut p, Wire::Spi4, (0, 0), (0, 1), (0, 1), &[0xf8, 0x00]);
            p.frame()
        };
        let (gfx, idf) = (draw(0x22, 0x00), draw(0x02, 0x40));
        assert_eq!(gfx[319], 0xf800);
        assert_eq!(gfx, idf);
    }
}
