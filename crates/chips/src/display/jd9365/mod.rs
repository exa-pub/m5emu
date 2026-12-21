//! JD9365: Jadard's MIPI-DSI driver (Waveshare's 8" and 10.1" 800 × 1280 and 3.4" 800 × 800
//! panels), driven in video mode: DCS commands and paged vendor registers (E0h selects the page,
//! `PanelSpec::e0_pages`)
//! as DSI packets, the picture as the SoC's stream. The model is `dcs::Panel` taking the stream;
//! the vendor registers are kept without effect. The driver reads RDDID (04h) and fails its
//! init without an answer (esp_lcd_jd9365 `panel_jd9365_init`); the bytes 93h 65h 04h are a guess
//! from the part number, as no datasheet is at hand.
use super::{Interface, PanelSpec};

pub const JD9365_800X1280: PanelSpec = PanelSpec { interface: Interface::Dsi, e0_pages: true, ..PanelSpec::dcs("JD9365", 800, 1280, [0x93, 0x65, 0x04]) };
pub const JD9365_800X800: PanelSpec = JD9365_800X1280.glass("JD9365", 800, 800, 0, 0);
pub const JD9365_720X720: PanelSpec = JD9365_800X1280.glass("JD9365", 720, 720, 0, 0);
pub const SPECS: &[PanelSpec] = &[JD9365_800X1280, JD9365_800X800, JD9365_720X720];
