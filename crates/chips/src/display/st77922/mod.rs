//! Sitronix ST77922: an LCD driver with the MIPI DCS command set on quad SPI (the model is
//! `dcs::Panel`): opcode 02h for commands, 32h for pixels, 0Bh to read, the command in bits 15..8
//! of the 32-bit word (espressif `esp_lcd_st77922` 2.1.1, `priv_include/st77922_interface.h`
//! L17-19, `esp_lcd_st77922_general.c` L140-166, L343-357: CASET, RASET, RAMWR). The boards'
//! own initialisation (vendor registers) leaves no state the picture depends on; MADCTL takes
//! the mirrors and BGR, not the row/column exchange (xiaozhi's LCDWIKI board asserts that
//! `swap_xy` is not supported). COLMOD 01h is taken to select 16 bits per pixel, as 55h does:
//! LCDWIKI's initialisation writes 01h and sends RGB565 (a guess from that board). The RAM is taken as the 320 × 480 the boards address (a guess);
//! RDDID reads 00h (a guess). Its touch side, on I2C 0x55, is `touch::st77922`.
use super::{Interface, PanelSpec};

pub const ST77922: PanelSpec = PanelSpec { interface: Interface::Qspi, colmod_01_16: true, ..PanelSpec::dcs("ST77922", 320, 480, [0, 0, 0]) };

pub const SPECS: &[PanelSpec] = &[ST77922];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::display::{dcs::Panel, test_util::*};

    /// esp_lcd_st77922 over QSPI: the application's table (two vendor registers here), SLPOUT,
    /// DISPON, then a window of pixels.
    #[test]
    fn qspi_bringup_then_pixels() {
        let mut p = Panel::new(ST77922);
        esp_lcd_bringup(&mut p, Wire::Qspi, false, 0x08, 0x55, &[(0xd0, &[0x02]), (0x66, &[0x02, 0x3f]), (0x11, &[]), (0x29, &[])], false);
        assert!(p.on && !p.sleeping);
        draw_bitmap(&mut p, Wire::Qspi, (0, 0), (319, 480), (0, 1), &[0x00, 0x1f]);
        assert_ne!(p.frame()[319], 0);
        // LCDWIKI ES3C35P: COLMOD 01h, then two bytes a pixel (MADCTL BGR on an RGB glass swaps red and blue)
        send(&mut p, Wire::Qspi, 0x3a, &[0x01]);
        draw_bitmap(&mut p, Wire::Qspi, (0, 0), (0, 2), (1, 2), &[0xf8, 0x00, 0x07, 0xe0]);
        assert_eq!((p.frame()[320], p.frame()[321]), (0x001f, 0x07e0));
    }
}
