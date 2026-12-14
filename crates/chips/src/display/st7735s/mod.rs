//! Sitronix ST7735S: 132 × 162 of display RAM with the MIPI DCS command set (the model is
//! `dcs::Panel`).
use super::PanelSpec;

/// An 80 × 160 glass, mounted half a turn from the controller's scan direction.
pub const ST7735S_80X160: PanelSpec = PanelSpec { bgr_glass: true, ips: true, upside_down: true, ..PanelSpec::dcs("ST7735S", 132, 162, [0x7c, 0x89, 0xf0]).glass("ST7735S", 80, 160, 26, 1) };
