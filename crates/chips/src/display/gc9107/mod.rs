//! GalaxyCore GC9107: 128 × 160 of display RAM with the MIPI DCS command set (the model is
//! `dcs::Panel`). RDDID answers 00h 91h 07h: LovyanGFX's autodetect and M5GFX's probe expect
//! 0x079100 under mask 0xFFFFFF (LGFX_AutoDetect_ESP32_all.hpp L1081, M5GFX
//! esp32s3_board_data.hpp L711-715). The AtomS3's 128 × 128 glass shows rows 32..159 of the RAM
//! and needs no inversion (M5GFX esp32s3_board_data.hpp L693-703); its colour filter is BGR: M5GFX
//! sets MADCTL.BGR for it, and M5Stack's AtomS3 demo then shows its images in their own colours
//! (M5AtomS3-UserDemo `src/img_res.c`: the cyan "WiFi SCAN" title). The 0.85" glass of the MagiClick
//! is driven in RGB order (xiaozhi's magiclick_c3_v2_board.cc L182).
use super::PanelSpec;

pub const GC9107: PanelSpec = PanelSpec { ramrd_dummy: 16, ..PanelSpec::dcs("GC9107", 128, 160, [0x00, 0x91, 0x07]) };
pub const GC9107_128X128: PanelSpec = PanelSpec { bgr_glass: true, ..GC9107.glass("GC9107-128x128", 128, 128, 0, 32) };

pub const SPECS: &[PanelSpec] = &[GC9107, GC9107_128X128];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::display::{dcs::Panel, test_util::*};

    #[test]
    fn m5gfx_probe_and_esp_iot_solution_bringup() {
        let mut p = Panel::new(GC9107_128X128);
        assert_eq!(lgfx_panel_id(&mut p, 0x04) & 0xff_ffff, 0x07_9100);
        // esp_lcd_gc9107.c panel_gc9107_init: SLPOUT, MADCTL, COLMOD, then the table at L178
        let table: &[(u8, &[u8])] = &[(0xb0, &[0xc0]), (0xb2, &[0x2f]), (0xb3, &[0x03]), (0xb6, &[0x19]), (0xb7, &[0x01]), (0xac, &[0xcb]), (0xab, &[0x0e]), (0xb4, &[0x04]), (0xa8, &[0x19]), (0xb8, &[0x08]), (0xe8, &[0x24]), (0xe9, &[0x48]), (0xea, &[0x22]), (0xc6, &[0x30]), (0xc7, &[0x18]), (0xf0, &[0x1f, 0x28, 0x04, 0x3e, 0x2a, 0x2e, 0x20, 0x00, 0x0c, 0x06, 0x00, 0x1c, 0x1f, 0x0f]), (0xf1, &[0x00, 0x2d, 0x2f, 0x3c, 0x6f, 0x1c, 0x0b, 0x00, 0x00, 0x00, 0x07, 0x0d, 0x11, 0x0f])];
        esp_lcd_bringup(&mut p, Wire::Spi4, true, 0x08, 0x55, table, false);
        draw_bitmap(&mut p, Wire::Spi4, (0, 32), (0, 1), (0, 1), &[0xff, 0xe0]);
        let f = p.frame();
        assert_eq!((f.len(), f[0]), (128 * 128, 0xffe0));
    }
}
