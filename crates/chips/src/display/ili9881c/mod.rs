//! ILI9881C: Ilitek's MIPI-DSI driver for 720 × 1280 glass (M5Stack Tab5 before 2025-10, Waveshare's
//! 7" ESP32-P4-WIFI6-Touch-LCD-7), driven in video mode: DCS commands and the vendor's paged
//! registers (FFh selects the page, `PanelSpec::ili_pages`) as DSI packets, the picture as the SoC's
//! stream. The model is `dcs::Panel` taking the stream; the vendor registers are kept without
//! effect. Drivers read the
//! IDs on page 1 (registers 00h..02h) only to log them (esp_lcd_ili9881c `panel_ili9881c_init`).
use super::{Interface, PanelSpec};

pub const ILI9881C_720X1280: PanelSpec = PanelSpec { interface: Interface::Dsi, ili_pages: true, ..PanelSpec::dcs("ILI9881C", 720, 1280, [0x98, 0x81, 0x0c]) };
pub const SPECS: &[PanelSpec] = &[ILI9881C_720X1280];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::display::{dcs::Panel, test_util::*, Display};

    /// CircuitPython's m5stack_tab5 `board.c` ends its table on page 1, whose 21h and 3Ah are
    /// vendor registers, not INVON and COLMOD.
    #[test]
    fn the_registers_of_another_page_are_not_commands() {
        let mut p = Panel::new(ILI9881C_720X1280);
        for (c, d) in [(0xffu8, &[0x98u8, 0x81, 0x00][..]), (0x3a, &[0x55]), (0xff, &[0x98, 0x81, 0x01]), (0x21, &[0x01]), (0x3a, &[0xa4])] { cmd(&mut p, c, d); }
        assert!(p.describe().contains("inverted false") && p.describe().contains("colmod 0x55"), "{}", p.describe());
        for (c, d) in [(0xffu8, &[0x98u8, 0x81, 0x00][..]), (0x21, &[])] { cmd(&mut p, c, d); }
        assert!(p.describe().contains("inverted true"), "{}", p.describe());
    }
}
