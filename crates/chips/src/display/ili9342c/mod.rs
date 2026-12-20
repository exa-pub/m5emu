//! ILITEK ILI9342C, and its revision ILI9342E: a 320 × 240 controller with the MIPI DCS command
//! set (the model is `dcs::Panel`). What tells it apart is its ID and, on the E, that the
//! extension registers read back what was written. Display Function Control (B6h) sets the scan
//! directions (second parameter: GS bit 6 the gates, SS bit 5 the sources, ILI9342C datasheet
//! B6h): UIFlow1 on the IPS glass sends 0Ah E0h 1Dh 04h, both reversed, with MADCTL C8h, which
//! together come out the right way up.
use super::PanelSpec;

pub const ILI9342C: PanelSpec = PanelSpec { id4: Some([0x00, 0x93, 0x42]), bgr_glass: true, ips: true, dfc_scan: true, ..PanelSpec::dcs("ILI9342C", 320, 240, [0xe3, 0x00, 0x23]) };
pub const ILI9342E: PanelSpec = PanelSpec { name: "ILI9342E", ext_readback: true, ..ILI9342C };
/// The older, not inverted glass of the first M5Stack cores.
pub const ILI9342C_TN: PanelSpec = PanelSpec { name: "ILI9342C-TN", ips: false, ..ILI9342C };
