//! ST7121: Sitronix's TDDI of the 5" 720 × 1280 glass on M5Stack's Tab5 from 2026-04-28, driven as
//! the ST7123 is (video mode over MIPI-DSI, DCS commands and vendor registers; xiaozhi's
//! `boards/m5stack/tab5/esp_lcd_st7121.c`, which reads nothing back). The model is `dcs::Panel`
//! taking the stream; the ID reads as zero. Its touch half is the ST7123's
//! (`chips::touch::st7123`, variant `St7121`): xiaozhi drives both with esp_lcd_touch_st7123 and
//! tells them apart by the firmware version register (1 here, 3 on the ST7123).
use super::{Interface, PanelSpec};

pub const ST7121_720X1280: PanelSpec = PanelSpec { interface: Interface::Dsi, madctl_mask: 0x0b, ..PanelSpec::dcs("ST7121", 720, 1280, [0, 0, 0]) };
pub const SPECS: &[PanelSpec] = &[ST7121_720X1280];
