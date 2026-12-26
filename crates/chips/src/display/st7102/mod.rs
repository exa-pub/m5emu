//! ST7102: Sitronix's MIPI-DSI driver of the 2.64" 480 × 480 panel on M5Stack's CoreP4X, driven in
//! video mode: DCS commands and vendor registers as DSI packets (xiaozhi's
//! `boards/m5stack/corep4x/m5stack_corep4x.cc` with its `esp_lcd_st7102` component), the picture as
//! the SoC's stream. The model is `dcs::Panel` taking the stream; the vendor registers are kept
//! without effect. The component may read RDDID (04h; its image carries "read ID failed"): the
//! bytes 71h 02h 00h are a **guess** from the part number, as the module sheet M5Stack links gives
//! no command table that could be read.
use super::{Interface, PanelSpec};

/// The CoreP4X's module. xiaozhi and M5GFX both send MADCTL 03h and turn their picture by half
/// (`LV_DISPLAY_ROTATION_180`, `rotation_offset` 2), so with 03h the glass shows the stream upside
/// down. That 03h does it, as on the ST7123 (its D1 and D0), and not a glass mounted turned, is a
/// **guess**: the module sheet has no command table.
pub const ST7102_480X480: PanelSpec = PanelSpec { interface: Interface::Dsi, madctl_mask: 0x0b, ..PanelSpec::dcs("ST7102", 480, 480, [0x71, 0x02, 0x00]) };
pub const SPECS: &[PanelSpec] = &[ST7102_480X480];
