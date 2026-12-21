//! ILI9881C: Ilitek's MIPI-DSI driver for 720 × 1280 glass (M5Stack Tab5 before 2025-10, Waveshare's
//! 7" ESP32-P4-WIFI6-Touch-LCD-7), driven in video mode: DCS commands and the vendor's paged
//! registers (`FF 98 81 0x` selects page 0..4) as DSI packets, the picture as the SoC's stream. The model is
//! `dcs::Panel` taking the stream; the vendor registers are kept without effect. Drivers read the
//! IDs on page 1 (registers 00h..02h) only to log them (esp_lcd_ili9881c `panel_ili9881c_init`).
use super::{Interface, Pages, PanelSpec};

pub const ILI9881C_720X1280: PanelSpec = PanelSpec { interface: Interface::Dsi, pages: Some(Pages { command: 0xff, prefix: &[0x98, 0x81], on: 0xff }), ..PanelSpec::dcs("ILI9881C", 720, 1280, [0x98, 0x81, 0x0c]) };
pub const SPECS: &[PanelSpec] = &[ILI9881C_720X1280];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::display::{dcs::Panel, test_util::*, Display};

    /// esp-bsp's esp_lcd_ili9881c.c: L156-196 write 01h, 11h, 20h, 21h and 29h on page 3 as
    /// registers with their own parameters.
    #[test]
    fn vendor_pages_do_not_reach_the_dcs_commands() {
        let mut p = Panel::new(ILI9881C_720X1280);
        send(&mut p, Wire::Spi4, 0xff, &[0x98, 0x81, 0x03]);
        for (c, a) in [(0x01u8, 0x00u8), (0x11, 0x00), (0x20, 0x02), (0x21, 0x09), (0x29, 0x03), (0x36, 0x00), (0x3a, 0xa9)] { send(&mut p, Wire::Spi4, c, &[a]); }
        assert_eq!((p.inverted, p.on, p.sleeping, p.status().resets), (false, false, true, 0));
        send(&mut p, Wire::Spi4, 0xff, &[0x98, 0x81, 0x00]);
        send(&mut p, Wire::Spi4, 0x11, &[]);
        send(&mut p, Wire::Spi4, 0x29, &[]);
        assert!(p.on && !p.sleeping && !p.inverted);
    }
}
