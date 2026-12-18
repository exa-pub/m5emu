//! ILI9881C: Ilitek's MIPI-DSI driver for 720 × 1280 glass (M5Stack Tab5 before 2025-10, Waveshare's
//! 7" ESP32-P4-WIFI6-Touch-LCD-7), driven in video mode: DCS commands and the vendor's paged
//! registers (FFh selects page 0..3) as DSI packets, the picture as the SoC's stream. The model is
//! `dcs::Panel` taking the stream; the vendor registers are kept without effect. Drivers read the
//! IDs on page 1 (registers 00h..02h) only to log them (esp_lcd_ili9881c `panel_ili9881c_init`).
use super::{Interface, PanelSpec};

pub const ILI9881C_720X1280: PanelSpec = PanelSpec { interface: Interface::Dsi, ..PanelSpec::dcs("ILI9881C", 720, 1280, [0x98, 0x81, 0x0c]) };
pub const SPECS: &[PanelSpec] = &[ILI9881C_720X1280];
