//! Sitronix ST7735S: 132 × 162 of display RAM with the MIPI DCS command set (the model is
//! `dcs::Panel`).
use super::PanelSpec;

/// An 80 × 160 glass, mounted half a turn from the controller's scan direction.
pub const ST7735S_80X160: PanelSpec = PanelSpec { bgr_glass: true, ips: true, upside_down: true, ramrd_dummy: 9, ..PanelSpec::dcs("ST7735S", 132, 162, [0x7c, 0x89, 0xf0]).glass("ST7735S", 80, 160, 26, 1) };
/// The 0.85" 128 × 128 glass of the AtomS3R V1B: the controller strapped for 132 × 132 and the
/// glass at (2, 1), mounted half a turn round (M5GFX `specs::atoms3r::panel_st7735s`: memory
/// 132 × 132, offset 2 / 1, rotation offset 2, inverted).
pub const ST7735S_128X128: PanelSpec = PanelSpec { bgr_glass: true, ips: true, upside_down: true, ramrd_dummy: 9, ..PanelSpec::dcs("ST7735S", 132, 132, [0x7c, 0x89, 0xf0]).glass("ST7735S-128x128", 128, 128, 2, 1) };
