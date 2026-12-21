//! Sitronix ST7789 (V, V2, V3, P3): 240 × 320 of display RAM with the MIPI DCS command set (the
//! model is `dcs::Panel`). Glass smaller than the RAM shows a window of it; RAMCTRL (B0h) can
//! make 16-bit pixels little-endian (esp-idf esp_lcd_panel_st7789.c L30, L112-116).
//!
//! RDDID answers 85h 85h 52h: LovyanGFX's autodetect expects 0x528585 under mask 0xFFFFFF
//! (LGFX_AutoDetect_ESP32_all.hpp L1257), M5GFX 0x85 / 0x81 in the low byte under mask 0xFB
//! (esp32_d0wdq6.inl L266). The RAM size is LovyanGFX's (Panel_ST7789.hpp L32).
use super::PanelSpec;

/// The whole 240 × 320 RAM behind the glass, normally-black IPS (drivers send INVON).
pub const ST7789: PanelSpec = PanelSpec { ips: true, ramctrl_endian: true, ramrd_dummy: 16, ..PanelSpec::dcs("ST7789", 240, 320, [0x85, 0x85, 0x52]) };
/// 240 × 240 at the top of the RAM (xiaozhi espressif/esp-sparkbot/config.h L26: no offset).
pub const ST7789_240X240: PanelSpec = ST7789.glass("ST7789-240x240", 240, 240, 0, 0);
/// 240 × 280, 20 rows down (xiaozhi kevin/sp-v3-dev/config.h L30-33).
pub const ST7789_240X280: PanelSpec = ST7789.glass("ST7789-240x280", 240, 280, 0, 20);
/// 240 × 284 (xiaozhi waveshare/esp32-s3-touch-lcd-1.83/config.h L35-38: no offset).
pub const ST7789_240X284: PanelSpec = ST7789.glass("ST7789-240x284", 240, 284, 0, 0);
/// A 135 × 240 glass in the middle of the RAM, BGR (M5GFX esp32_d0wdq6_board_data.hpp L47: StickC Plus).
pub const ST7789V2_135X240: PanelSpec = PanelSpec { bgr_glass: true, ..ST7789.glass("ST7789V2", 135, 240, 52, 40) };

pub const SPECS: &[PanelSpec] = &[ST7789, ST7789_240X240, ST7789_240X280, ST7789_240X284, ST7789V2_135X240];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::display::{dcs::Panel, test_util::*};

    #[test]
    fn lovyangfx_autodetect_recognises_it() {
        let mut p = Panel::new(ST7789);
        assert_eq!(lgfx_panel_id(&mut p, 0x04) & 0xff_ffff, 0x52_8585);
    }

    #[test]
    fn esp_idf_bringup_and_a_little_endian_bitmap() {
        // esp_lcd_panel_st7789.c panel_st7789_init L187-198: SLPOUT, MADCTL, COLMOD 55h, RAMCTRL 00h F0h|08h
        let mut p = Panel::new(ST7789_240X280);
        esp_lcd_bringup(&mut p, Wire::Spi4, true, 0x00, 0x55, &[(0xb0, &[0x00, 0xf8])], true);
        // the application's set_gap(0, 20), then a red pixel at (3, 0) sent low byte first
        draw_bitmap(&mut p, Wire::Spi4, (0, 20), (3, 4), (0, 1), &0xf800u16.to_le_bytes());
        let f = p.frame();
        assert_eq!((f.len(), f[3]), (240 * 280, 0xf800));
    }
}
