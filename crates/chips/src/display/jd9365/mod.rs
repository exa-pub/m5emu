//! JD9365: Jadard's MIPI-DSI driver (Waveshare's 8" and 10.1" 800 × 1280 and 3.4" 800 × 800
//! panels), driven in video mode: DCS commands and paged vendor registers (E0h selects the page)
//! as DSI packets, the picture as the SoC's stream. The model is `dcs::Panel` taking the stream;
//! the vendor registers are kept without effect. The init table writes 01h, 11h, 21h, 29h and 36h
//! on pages 01h..04h as registers with their own parameters ([esp_lcd_jd9365.c][1] L155-329).
//!
//! [1]: https://github.com/espressif/esp-iot-solution/blob/4c36ce8d37a84ece8a6d79df0efa7b2a0da1192f/components/display/lcd/esp_lcd_jd9365/esp_lcd_jd9365.c#L149-L334
//! The driver reads RDDID (04h) and fails its
//! init without an answer (esp_lcd_jd9365 `panel_jd9365_init`); the bytes 93h 65h 04h are a guess
//! from the part number, as no datasheet is at hand.
use super::{Interface, Pages, PanelSpec};

pub const JD9365_800X1280: PanelSpec = PanelSpec { interface: Interface::Dsi, pages: Some(Pages { command: 0xe0, prefix: &[], on: 0xff }), ..PanelSpec::dcs("JD9365", 800, 1280, [0x93, 0x65, 0x04]) };
pub const JD9365_800X800: PanelSpec = JD9365_800X1280.glass("JD9365", 800, 800, 0, 0);
pub const JD9365_720X720: PanelSpec = JD9365_800X1280.glass("JD9365", 720, 720, 0, 0);
pub const SPECS: &[PanelSpec] = &[JD9365_800X1280, JD9365_800X800, JD9365_720X720];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::display::{dcs::Panel, test_util::*, Display};

    /// The rows of esp_lcd_jd9365.c's table that share a code with a DCS command, and its end.
    #[test]
    fn vendor_pages_do_not_reach_the_dcs_commands() {
        let mut p = Panel::new(JD9365_800X800);
        for (c, a) in [(0xe0u8, 0x01u8), (0x01, 0x4e), (0x3a, 0x01), (0xe0, 0x02), (0x01, 0x47), (0x11, 0x57), (0x20, 0x1f), (0x21, 0x1f), (0x29, 0x35), (0xe0, 0x04), (0x36, 0x59)] {
            send(&mut p, Wire::Spi4, c, &[a]);
        }
        assert_eq!((p.inverted, p.on, p.sleeping, p.madctl, p.status().resets), (false, false, true, 0, 0));
        for (c, a) in [(0xe0u8, 0x00u8), (0x11, 0x00), (0x29, 0x00)] { send(&mut p, Wire::Spi4, c, &[a]); }
        assert!(p.on && !p.sleeping && !p.inverted);
    }
}
