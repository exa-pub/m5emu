//! EK79007: Fitipower's MIPI-DSI driver for 1024 × 600 glass, driven in video mode (DPI): the
//! SoC sends DCS commands and vendor registers as DSI packets and streams the picture. The model
//! is `dcs::Panel` taking the stream (`rgb_frame`); the vendor registers (B2h lane count, 80h..86h
//! gamma and timing) are kept and do not change the picture. 1024 × 600 from esp-iot-solution's
//! `esp_lcd_ek79007.h` (`EK79007_1024_600_PANEL_60HZ_CONFIG`). The glass lights once the controller
//! is out of sleep: the driver sends no DISPON (`PanelSpec::on_at_reset`).
//!
//! 36h holds only the scan directions UPDN (D1) and SHLR (D0) (datasheet p. 26), and it rules only
//! with the PINCTL pin low; PINCTL high, its default, gives them to the UPDN and SHLR pins (p. 12).
//! The 7" glasses bring these two pins out and not PINCTL, and their boards strap them, so a glass
//! is described as its straps leave it and 36h turns nothing (`madctl_mask` 0).
use super::{Interface, PanelSpec};

pub const EK79007: PanelSpec = PanelSpec { interface: Interface::Dsi, on_at_reset: true, madctl_mask: 0, ..PanelSpec::dcs("EK79007", 1024, 600, [0, 0, 0]) };
pub const SPECS: &[PanelSpec] = &[EK79007];
