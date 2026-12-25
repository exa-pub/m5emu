//! HI8561: Himax's touch-and-display driver (TDDI) of the 4.05" 540 × 1168 TFT on LILYGO's
//! T-Display-P4, driven in video mode over two MIPI-DSI lanes: DCS commands and vendor registers
//! as DSI packets (xiaozhi's `boards/lilygo/t-display-p4/hi8561_driver.cc`, whose init table it
//! sends), the picture as the SoC's stream. The model is `dcs::Panel` taking the stream; the vendor
//! registers are kept without effect. xiaozhi's driver reads nothing back; LILYGO's drivers check
//! RDID1 (DAh) and RDID2 (DBh) for 85h and 61h (cpp_bus_driver `hi8561.h` `kChipId = 0x8561`, read
//! from `kRoChipIdStart = 0xDA` on; esp-claw's `esp_lcd_hi8561.c`, `HI8561_PANEL_ID`). RDID3 (DCh)
//! is unknown and reads as zero. The touch half (I2C 0x68, memory read by 32-bit address) is
//! `chips::touch::hi8561`, in `touch.rs` here.
use super::{Interface, PanelSpec};

pub const HI8561_540X1168: PanelSpec = PanelSpec { interface: Interface::Dsi, madctl_mask: 0xff, ..PanelSpec::dcs("HI8561", 540, 1168, [0x85, 0x61, 0]) };
pub const SPECS: &[PanelSpec] = &[HI8561_540X1168];
