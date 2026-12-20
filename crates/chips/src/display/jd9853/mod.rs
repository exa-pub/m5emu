//! Jadard JD9853: a TFT controller with the MIPI DCS command set (the model is `dcs::Panel`):
//! CASET, RASET, RAMWR, MADCTL, COLMOD, INVON/INVOFF, SLPOUT, DISPON. Its vendor registers — the
//! DFh 98h 53h password and the DEh page select in front of the power and gamma tables of
//! M5GFX's and LovyanGFX's `Panel_JD9853.hpp` init list and of M5Stack's Chain Captain User Demo
//! (`main/hal/hal_display.cpp`) — are accepted and ignored.
//!
//! Stub, from drivers only (no datasheet is published): the RAM is taken to be 240 × 320, the
//! `memory_height` the Chain Captain's User Demo gives the panel (with `offset_rotation` 2, the
//! 240 × 240 glass then sits at the top of the RAM mounted half a turn); RDDID's answer is unknown
//! (the drivers do not read it) and taken as zero.
use super::PanelSpec;

pub const JD9853: PanelSpec = PanelSpec::dcs("JD9853", 240, 320, [0x00, 0x00, 0x00]);
/// The Chain Captain's 1.54" 240 × 240 glass (HSD015BPN2-A0): the top of the RAM, mounted half a
/// turn (the User Demo's `offset_rotation = 2`), not inverted.
pub const JD9853_240X240: PanelSpec = PanelSpec { upside_down: true, ..JD9853.glass("JD9853-240x240", 240, 240, 0, 0) };

pub const SPECS: &[PanelSpec] = &[JD9853, JD9853_240X240];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::display::{dcs::Panel, test_util::*};

    #[test]
    fn m5gfx_bringup_and_a_pixel() {
        // Panel_JD9853's list: SWRESET, the DFh password, page 0 tables, page 1, back to page 0,
        // then SLPOUT and DISPON; COLMOD 05h
        let table: &[(u8, &[u8])] = &[(0xdf, &[0x98, 0x53]), (0xde, &[0x00]), (0xb2, &[0x38]), (0xb7, &[0x00, 0x29, 0x00, 0x51]),
            (0xde, &[0x01]), (0xbb, &[0x04]), (0xde, &[0x00]), (0x11, &[]), (0x29, &[])];
        let mut p = Panel::new(JD9853_240X240);
        esp_lcd_bringup(&mut p, Wire::Spi4, false, 0xc0, 0x05, table, false);
        draw_bitmap(&mut p, Wire::Spi4, (0, 80), (0, 1), (0, 1), &[0xf8, 0x00]);
        let f = p.frame();
        assert_eq!(f.len(), 240 * 240);
        assert_ne!(f[0], 0, "mirrored in both axes, the last RAM cell's pixel shows at the top left");
    }
}
