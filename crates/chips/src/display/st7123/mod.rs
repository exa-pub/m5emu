//! ST7123: Sitronix's touch-and-display driver (TDDI) of the 5" 720 × 1280 glass on M5Stack's Tab5
//! (units from 2025-10), driven in video mode over two MIPI-DSI lanes: DCS commands and vendor
//! registers as DSI packets (xiaozhi's `boards/m5stack/tab5/esp_lcd_st7123.c`, whose init table it
//! sends), the picture as the SoC's stream. The model is `dcs::Panel` taking the stream; the vendor
//! registers are kept without effect. xiaozhi's driver reads RDDID (04h, three bytes) only to log
//! it (`esp_lcd_st7123.c` L209-211); no source gives its value, so the ID reads as zero. The touch half (I2C 0x55,
//! 16-bit register addresses) is `chips::touch::st7123`, in `touch.rs` here.
use super::{Interface, PanelSpec};

pub const ST7123_720X1280: PanelSpec = PanelSpec { interface: Interface::Dsi, madctl_mask: 0x0b, ..PanelSpec::dcs("ST7123", 720, 1280, [0, 0, 0]) };
pub const SPECS: &[PanelSpec] = &[ST7123_720X1280];
