//! HX8394: Himax's MIPI-DSI driver for 720 × 1280 glass (Waveshare's 5" ESP32-P4-WIFI6-Touch-LCD-5),
//! driven in video mode: DCS commands and vendor registers as DSI packets, the picture as the SoC's
//! stream. The model is `dcs::Panel` taking the stream; the vendor registers are kept without
//! effect. The driver reads nothing back (esp_lcd_hx8394).
use super::{Interface, PanelSpec};

pub const HX8394_720X1280: PanelSpec = PanelSpec { interface: Interface::Dsi, ..PanelSpec::dcs("HX8394", 720, 1280, [0x83, 0x94, 0x0f]) };
pub const SPECS: &[PanelSpec] = &[HX8394_720X1280];
