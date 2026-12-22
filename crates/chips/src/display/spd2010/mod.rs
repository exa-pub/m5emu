//! Solomon SPD2010: a display driver with integrated touch, 412 × 412 behind a round glass, the
//! MIPI DCS command set on quad SPI (the model is `dcs::Panel`): every selection starts with
//! `opcode << 24 | command << 8`, 02h for a command, 32h for pixels, 0Bh to read (esp-iot-solution
//! esp_lcd_spd2010.c L23-25). Its long vendor table selects pages with `FF 20 10 xx`; a page other
//! than 00h holds vendor registers that share codes with the DCS commands (21h, 11h, 2Ah…), so
//! they are kept, not executed, until page 00h comes back (`Pages::Spd2010`). The driver sends no
//! INVON: the glass shows the RAM as written; it mirrors with MADCTL bits 1 (X) and 0 (Y). RDDID is not known: it reads 00h (a guess). The
//! touch part is `chips::touch::spd2010` (touch.rs here).
use super::{Interface, Pages, PanelSpec};

pub const SPD2010: PanelSpec = PanelSpec { interface: Interface::Qspi, pages: Pages::Spd2010, madctl_mask: 0xff, ..PanelSpec::dcs("SPD2010", 412, 412, [0, 0, 0]) };

pub const SPECS: &[PanelSpec] = &[SPD2010];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::display::{dcs::Panel, test_util::*};

    /// esp_lcd_spd2010.c panel_spd2010_init: MADCTL, COLMOD, then (in part) the vendor table:
    /// its vendor registers 21h, 2Ah and 11h on pages 12h/10h must not act as DCS commands.
    #[test]
    fn esp_iot_solution_bringup_keeps_vendor_pages_apart() {
        let mut p = Panel::new(SPD2010);
        for (c, params) in [(0x01, &[][..]), (0x36, &[0x00]), (0x3a, &[0x55]),
                            (0xff, &[0x20, 0x10, 0x10]), (0x0c, &[0x11]), (0x11, &[0x11]), (0x21, &[0x81]), (0x2a, &[0x05, 0x00, 0x00, 0x01]),
                            (0xff, &[0x20, 0x10, 0x12]), (0x21, &[0x70]),
                            (0xff, &[0x20, 0x10, 0x00]), (0x11, &[]), (0x29, &[])] {
            qspi(&mut p, 0x02, c, params);
        }
        assert!(!p.inverted, "21h on a vendor page is not INVON");
        assert!(p.on && !p.sleeping);
        draw_bitmap(&mut p, Wire::Qspi, (0, 0), (8, 12), (400, 402), &[0x07, 0xe0]);
        assert_eq!(p.frame()[400 * 412 + 8], 0x07e0, "the window is the driver's, not the vendor 2Ah's");
    }
}
