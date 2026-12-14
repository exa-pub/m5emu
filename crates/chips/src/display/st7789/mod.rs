//! Sitronix ST7789 (V2): 240 × 320 of display RAM with the MIPI DCS command set (the model is
//! `display::Panel`). Glass smaller than the RAM shows a window of it.
use super::PanelSpec;

/// A 135 × 240 glass in the middle of the RAM.
pub const ST7789V2_135X240: PanelSpec = PanelSpec { name: "ST7789V2", mem_width: 240, mem_height: 320, x_offset: 52, y_offset: 40, width: 135, height: 240,
                                                    id: [0x85, 0x85, 0x52], bgr_glass: true, ips: true, ext_readback: false, upside_down: false };
