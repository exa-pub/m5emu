//! JD9365: Jadard's MIPI-DSI driver (Waveshare's 8" and 10.1" 800 × 1280 and 3.4" 800 × 800
//! panels), driven in video mode: DCS commands and paged vendor registers
//! (`Pages::Jd9365`) as DSI packets, the picture as the SoC's stream. The model is `dcs::Panel` taking the stream;
//! the vendor registers are kept without effect. The driver reads RDDID (04h) and fails its
//! init without an answer (esp_lcd_jd9365 `panel_jd9365_init`); the bytes 93h 65h 04h are a guess
//! from the part number, as the datasheet leaves them to the module's maker (p. 131).
use super::{Interface, Pages, PanelSpec};

pub const JD9365_800X1280: PanelSpec = PanelSpec { interface: Interface::Dsi, madctl_mask: 0xff, pages: Pages::Jd9365, ..PanelSpec::dcs("JD9365", 800, 1280, [0x93, 0x65, 0x04]) };
pub const JD9365_800X800: PanelSpec = JD9365_800X1280.glass("JD9365", 800, 800, 0, 0);
pub const JD9365_720X720: PanelSpec = JD9365_800X1280.glass("JD9365", 720, 720, 0, 0);
pub const SPECS: &[PanelSpec] = &[JD9365_800X1280, JD9365_800X800, JD9365_720X720];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::display::{dcs::Panel, test_util::cmd};

    /// esp_lcd_jd9365.c L237-L333: page 2 holds registers 10h..2Bh, page 4 its own 36h.
    #[test]
    fn page_registers_are_not_dcs_commands() {
        let mut p = Panel::new(JD9365_800X1280);
        cmd(&mut p, 0xe0, &[0x02]);
        for (r, v) in [(0x10, 0x5f), (0x11, 0x57), (0x20, 0x1f), (0x21, 0x1f), (0x28, 0x77), (0x29, 0x35)] { cmd(&mut p, r, &[v]); }
        cmd(&mut p, 0xe0, &[0x04]); cmd(&mut p, 0x36, &[0x59]);
        assert!(!p.inverted && !p.on && p.sleeping && p.madctl == 0);
        cmd(&mut p, 0xe0, &[0x00]); cmd(&mut p, 0x11, &[0x00]); cmd(&mut p, 0x29, &[0x00]);
        assert!(!p.inverted && p.on && !p.sleeping);
    }
}
