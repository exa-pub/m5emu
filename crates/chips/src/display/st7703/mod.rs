//! ST7703: Sitronix's MIPI-DSI driver for 720 × 720 glass (Waveshare's 4" panels), driven in video
//! mode: DCS commands and vendor registers as DSI packets, the picture as the SoC's stream. The
//! model is `dcs::Panel` taking the stream (`rgb_frame`); the vendor registers are kept without
//! effect. RDDID (04h) answers 38h 21h 1Fh, the ID Waveshare's panel probe tells the ST7703 by
//! (waveshare_boards ea1460dd, `boards/esp32_p4_wifi6_touch_lcd_4b/lcd_panel_probe.c`).
use super::{Interface, PanelSpec, StreamScan};

pub const ST7703_720X720: PanelSpec = PanelSpec { interface: Interface::Dsi, stream_scan: StreamScan::MadctlMy, ..PanelSpec::dcs("ST7703", 720, 720, [0x38, 0x21, 0x1f]) };
pub const SPECS: &[PanelSpec] = &[ST7703_720X720];
