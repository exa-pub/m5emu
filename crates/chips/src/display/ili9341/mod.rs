//! ILITEK ILI9341: 240 × 320 of display RAM with the MIPI DCS command set (the model is
//! `dcs::Panel`; RAM size from LovyanGFX Panel_ILI9341.hpp L32). RDID4 (D3h) answers 00h 93h 41h
//! after its dummy byte (datasheet V1.11 §8.3.23); RDDID is the module's and reads 00h, which is
//! what LovyanGFX's autodetect expects of an ILI9341 before it checks that RDDST is not zero
//! (LGFX_AutoDetect_ESP32_all.hpp L782-786, L1606). The glass of the common modules is BGR (a
//! guess per module: esp-bsp's examples select BGR order). Display Function Control (B6h) turns the
//! scan directions (SS, GS; datasheet §8.3.7): LovyanGFX's table sets GS, TFT_eSPI's and esp-bsp's
//! do not.
use super::PanelSpec;

pub const ILI9341: PanelSpec = PanelSpec { id4: Some([0x00, 0x93, 0x41]), bgr_glass: true, dfc_scan: true, ..PanelSpec::dcs("ILI9341", 240, 320, [0x00, 0x00, 0x00]) };
/// IPS modules (ILI9341V on the LCDWIKI boards) need INVON.
pub const ILI9341_IPS: PanelSpec = PanelSpec { name: "ILI9341V", ips: true, ..ILI9341 };

pub const SPECS: &[PanelSpec] = &[ILI9341, ILI9341_IPS];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::display::{dcs::Panel, test_util::*};

    #[test]
    fn lovyangfx_autodetect_and_rdid4() {
        let mut p = Panel::new(ILI9341);
        assert_eq!(lgfx_panel_id(&mut p, 0x04) & 0xff, 0x00);
        assert_ne!(lgfx_panel_id(&mut p, 0x09) & 0xff_ffff, 0, "RDDST answers");
        // D3h: dummy byte, then 00 93 41 (one dummy clock, like RDDID)
        assert_eq!(bitbang_read(&mut p, 0xd3, 1, 24), 0x00_9341);
    }

    #[test]
    fn esp_bsp_bringup_draws() {
        // esp_lcd_ili9341.c panel_ili9341_init L244-251: SLPOUT, MADCTL, COLMOD, then the table at L190
        let table: &[(u8, &[u8])] = &[(0xcf, &[0x00, 0xaa, 0xe0]), (0xed, &[0x67, 0x03, 0x12, 0x81]), (0xe8, &[0x8a, 0x01, 0x78]), (0xcb, &[0x39, 0x2c, 0x00, 0x34, 0x02]), (0xf7, &[0x20]), (0xf7, &[0x20]), (0xea, &[0x00, 0x00]), (0xc0, &[0x23]), (0xc1, &[0x11]), (0xc5, &[0x43, 0x4c]), (0xc7, &[0xa0]), (0xb1, &[0x00, 0x1b]), (0xf2, &[0x00]), (0x26, &[0x01]), (0xe0, &[0x1f, 0x36, 0x36, 0x3a, 0x0c, 0x05, 0x4f, 0x87, 0x3c, 0x08, 0x11, 0x35, 0x19, 0x13, 0x00]), (0xe1, &[0x00, 0x09, 0x09, 0x05, 0x13, 0x0a, 0x30, 0x78, 0x43, 0x07, 0x0e, 0x0a, 0x26, 0x2c, 0x1f]), (0xb7, &[0x07]), (0xb6, &[0x08, 0x82, 0x27])];
        let mut p = Panel::new(ILI9341);
        esp_lcd_bringup(&mut p, Wire::Spi4, true, 0x08, 0x55, table, false);
        draw_bitmap(&mut p, Wire::Spi4, (0, 0), (0, 1), (319, 320), &[0xf8, 0x00]);
        assert_eq!(p.frame()[319 * 240], 0xf800);
        // a glass with its gate lines reversed shows RAM row 319 at the top
        let mut p = Panel::new(PanelSpec { rows_reversed: true, ..ILI9341 });
        esp_lcd_bringup(&mut p, Wire::Spi4, true, 0x08, 0x55, table, false);
        draw_bitmap(&mut p, Wire::Spi4, (0, 0), (0, 1), (319, 320), &[0xf8, 0x00]);
        assert_eq!(p.frame()[0], 0xf800);
        // and one with its source lines reversed shows RAM column 239 at the left
        let mut p = Panel::new(PanelSpec { cols_reversed: true, ..ILI9341 });
        esp_lcd_bringup(&mut p, Wire::Spi4, true, 0x08, 0x55, table, false);
        draw_bitmap(&mut p, Wire::Spi4, (0, 0), (239, 240), (0, 1), &[0xf8, 0x00]);
        assert_eq!(p.frame()[0], 0xf800);
    }
}
