//! EK79007: Fitipower's MIPI-DSI driver for 1024 × 600 glass, driven in video mode (DPI): the
//! SoC sends DCS commands and vendor registers as DSI packets and streams the picture. The model
//! is `dcs::Panel` taking the stream (`rgb_frame`); the vendor registers (B2h lane count, 80h..86h
//! gamma and timing) are kept and do not change the picture. 1024 × 600 from esp-iot-solution's
//! `esp_lcd_ek79007.h` (`EK79007_1024_600_PANEL_60HZ_CONFIG`). The glass lights once the controller
//! is out of sleep: the driver sends no DISPON (`PanelSpec::on_at_reset`).
use super::{Interface, PanelSpec};

pub const EK79007: PanelSpec = PanelSpec { interface: Interface::Dsi, on_at_reset: true, ..PanelSpec::dcs("EK79007", 1024, 600, [0, 0, 0]) };
pub const SPECS: &[PanelSpec] = &[EK79007];
