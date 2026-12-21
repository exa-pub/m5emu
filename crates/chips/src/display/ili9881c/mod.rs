//! ILI9881C: Ilitek's MIPI-DSI driver for 720 × 1280 glass (M5Stack Tab5 before 2025-10, Waveshare's
//! 7" ESP32-P4-WIFI6-Touch-LCD-7), driven in video mode: DCS commands and the vendor's paged
//! registers (`Pages::Ili9881`) as DSI packets, the picture as the SoC's stream. The model is
//! `dcs::Panel` taking the stream; the vendor registers are kept without effect. Drivers read the
//! IDs on page 1 (registers 00h..02h) only to log them (esp_lcd_ili9881c `panel_ili9881c_init`).
use super::{Interface, Pages, PanelSpec};

pub const ILI9881C_720X1280: PanelSpec = PanelSpec { interface: Interface::Dsi, pages: Pages::Ili9881, ..PanelSpec::dcs("ILI9881C", 720, 1280, [0x98, 0x81, 0x0c]) };
pub const SPECS: &[PanelSpec] = &[ILI9881C_720X1280];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::display::{dcs::Panel, test_util::cmd};

    /// The vendors' tables write 21h, 28h and 29h on the vendor pages: neither INVON nor DISPOFF.
    #[test]
    fn page_registers_are_not_dcs_commands() {
        let mut p = Panel::new(ILI9881C_720X1280);
        cmd(&mut p, 0xff, &[0x98, 0x81, 0x03]);
        for (r, v) in [(0x20, 0x02), (0x21, 0x09), (0x28, 0x55), (0x29, 0x03), (0x36, 0x00), (0x3a, 0x00)] { cmd(&mut p, r, &[v]); }
        assert!(!p.inverted && !p.on);
        cmd(&mut p, 0xff, &[0x98, 0x81, 0x00]);
        cmd(&mut p, 0x11, &[]); cmd(&mut p, 0x29, &[]);
        assert!(!p.inverted && p.on && !p.sleeping);
    }
}
