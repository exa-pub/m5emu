//! Sitronix ST7735S: 132 × 162 of display RAM with the MIPI DCS command set (the model is
//! `display::Panel`).
use super::PanelSpec;

/// An 80 × 160 glass, mounted half a turn from the controller's scan direction.
pub const ST7735S_80X160: PanelSpec = PanelSpec { name: "ST7735S", mem_width: 132, mem_height: 162, x_offset: 26, y_offset: 1, width: 80, height: 160,
                                                  id: [0x7c, 0x89, 0xf0], bgr_glass: true, ips: true, ext_readback: false, upside_down: true };
