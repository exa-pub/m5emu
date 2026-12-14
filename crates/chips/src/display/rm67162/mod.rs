//! Raydium RM67162: an AMOLED driver with 240 × 536 of display RAM and the MIPI DCS command set,
//! on quad SPI (the model is `dcs::Panel`). LilyGO's T-Display-S3-AMOLED factory example frames
//! every selection as `opcode << 24 | command << 8`: 02h for a command with its parameters on
//! one line, 32h for pixels on four (`examples/factory/rm67162.cpp`, `lcd_send_cmd` and
//! `lcd_PushColors`). Its init sends SLPOUT, COLMOD 55h, WRDISBV 00h, DISPON, WRDISBV D0h
//! (`rm67162_qspi_init`): luminance follows WRDISBV (51h), FFh the highest. Guesses: WRDISBV
//! resets to 00h; RDDID reads 00h (nothing the drivers checked reads it).
use super::{Interface, PanelSpec};

pub const RM67162: PanelSpec = PanelSpec { interface: Interface::Qspi, emissive: true, brightness_reset: 0x00, ..PanelSpec::dcs("RM67162", 240, 536, [0, 0, 0]) };

pub const SPECS: &[PanelSpec] = &[RM67162];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::display::{dcs::Panel, test_util::*};

    #[test]
    fn lilygo_factory_bringup_over_qspi() {
        let mut p = Panel::new(RM67162);
        // rm67162_qspi_init, then lcd_setRotation(0) (MADCTL RGB) and a window
        for (c, params) in [(0x11, &[][..]), (0x3a, &[0x55]), (0x51, &[0x00]), (0x29, &[]), (0x51, &[0xff]), (0x36, &[0x00]),
                            (0x2a, &[0x00, 0x00, 0x00, 0xef]), (0x2b, &[0x02, 0x00, 0x02, 0x17]), (0x2c, &[])] {
            qspi(&mut p, 0x02, c, params);
        }
        qspi(&mut p, 0x32, 0x2c, &[0xf8, 0x00]);
        assert_eq!(p.frame()[512 * 240], 0xf800, "row 512 written at full brightness");
        qspi(&mut p, 0x02, 0x51, &[0x00]);
        assert!(p.frame().iter().all(|&px| px == 0), "WRDISBV 00h is dark");
    }
}
