//! NV3023: a small-panel TFT controller with the MIPI DCS command set (the model is
//! `dcs::Panel`): CASET, RASET, RAMWR, MADCTL (MY, MX, MV, BGR), COLMOD, INVON/INVOFF, SLPOUT,
//! DISPON (Arduino_GFX `Arduino_NV3023.h` L16-56). Its vendor registers (the gamma and power
//! tables behind the FFh A5h unlock that xiaozhi's boards send) are accepted and ignored.
//!
//! Stub, from drivers only (no datasheet is published): the RAM is taken to be 128 × 128, the
//! size Arduino_GFX defaults to (`NV3023_TFTWIDTH`/`HEIGHT`, L9-10) and the one at which the
//! 0.85" panels of the Xingzhi Cube and the Magiclick 2.4 show an upright picture with xiaozhi's
//! zero offsets and MADCTL.MY; RDDID's answer is unknown (no driver reads it) and taken as zero.
use super::PanelSpec;

pub const NV3023: PanelSpec = PanelSpec::dcs("NV3023", 128, 128, [0x00, 0x00, 0x00]);

pub const SPECS: &[PanelSpec] = &[NV3023];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::display::{dcs::Panel, test_util::*};

    #[test]
    fn xiaozhi_bringup_and_a_pixel() {
        // xiaozhi nologo/xingzhi-cube-0.85tft-wifi: the vendor table (FFh A5h unlock, COLMOD 65h,
        // gamma 70h..AFh, FFh 00h lock), SLPOUT and DISPON, BGR order, no inversion
        let table: &[(u8, &[u8])] = &[(0xff, &[0xa5]), (0x3e, &[0x09]), (0x3a, &[0x65]), (0x82, &[0x00]), (0x98, &[0x00]), (0x63, &[0x0f]), (0x64, &[0x0f]),
            (0xb4, &[0x34]), (0xb5, &[0x30]), (0x83, &[0x03]), (0x70, &[0x09]), (0xa0, &[0x04]), (0xaf, &[0x08]), (0xff, &[0x00]), (0x11, &[]), (0x29, &[])];
        let mut p = Panel::new(NV3023);
        esp_lcd_bringup(&mut p, Wire::Spi4, false, 0x08, 0x55, table, false);
        draw_bitmap(&mut p, Wire::Spi4, (0, 0), (0, 1), (0, 1), &[0xf8, 0x00]);
        let f = p.frame();
        assert_eq!(f.len(), 128 * 128);
        assert_ne!(f[0], 0, "the pixel landed in the first cell");
    }
}
