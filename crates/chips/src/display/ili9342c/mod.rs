//! ILITEK ILI9342C, and its revision ILI9342E: a 320 × 240 controller with the MIPI DCS command
//! set (the model is `display::Panel`). What tells it apart is its ID and, on the E, that the
//! extension registers read back what was written.
use super::PanelSpec;

pub const ILI9342C: PanelSpec = PanelSpec { name: "ILI9342C", mem_width: 320, mem_height: 240, x_offset: 0, y_offset: 0, width: 320, height: 240,
                                            id: [0xe3, 0x00, 0x23], bgr_glass: true, ips: true, ext_readback: false, upside_down: false };
pub const ILI9342E: PanelSpec = PanelSpec { name: "ILI9342E", ext_readback: true, ..ILI9342C };
/// The older, not inverted glass of the first M5Stack cores.
pub const ILI9342C_TN: PanelSpec = PanelSpec { name: "ILI9342C-TN", ips: false, ..ILI9342C };
