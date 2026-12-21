//! JD9165: Jadard's MIPI-DSI driver for 1024 × 600 glass (Guition's JC1060P470), driven in video
//! mode: the SoC sends DCS commands and paged vendor registers (`30h xx` selects page xx,
//! `PanelSpec::pages`) as DSI packets and streams the picture. The model is `dcs::Panel` taking
//! the stream; the vendor registers are kept without effect. 1024 × 600 from esp-iot-solution's
//! `esp_lcd_jd9165.h` (`JD9165_1024_600_PANEL_60HZ_DPI_CONFIG`) and the vendor package's copy of
//! the driver (`esp_lcd_jd9165.c`), whose init reads RDDID (04h, three bytes) and fails without an
//! answer, sends MADCTL, then the vendor table on pages 01h..0Dh, back to page 00h, SLPOUT and
//! DISPON. RDDID's value is not checked by the driver; the bytes here (zero) are a guess.
use super::{Interface, Pages, PanelSpec};

pub const JD9165: PanelSpec = PanelSpec { interface: Interface::Dsi, pages: Some(Pages { command: 0x30, prefix: &[], on: 0xff }), ..PanelSpec::dcs("JD9165", 1024, 600, [0x00, 0x00, 0x00]) };
pub const SPECS: &[PanelSpec] = &[JD9165];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::display::{dcs::Panel, test_util::*, Display};

    #[test]
    fn vendor_pages_do_not_reach_the_dcs_commands() {
        let mut p = Panel::new(JD9165);
        // page 01h: 29h 04h and 20h 04h are vendor registers, not DISPON / INVOFF; page 0Dh: 10h and
        // 11h are not SLPIN / SLPOUT; back on page 00h SLPOUT and DISPON take effect
        for (c, a) in [(0x30u8, &[0x01u8][..]), (0x29, &[0x04]), (0x21, &[0x04]), (0x30, &[0x0d]), (0x10, &[0x0c]), (0x11, &[0x0c]), (0x30, &[0x00])] {
            send(&mut p, Wire::Spi4, c, a);
        }
        assert!(!p.status().on, "page 01h's 29h is not DISPON");
        send(&mut p, Wire::Spi4, 0x11, &[]);
        send(&mut p, Wire::Spi4, 0x29, &[]);
        let st = p.status();
        assert!(st.on && !st.sleeping, "on page 00h they are");
    }
}
