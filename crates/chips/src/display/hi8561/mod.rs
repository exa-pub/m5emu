//! HI8561: Himax's touch-and-display driver (TDDI) of the 4.05" 540 × 1168 TFT on LILYGO's
//! T-Display-P4, driven in video mode over two MIPI-DSI lanes: DCS commands and vendor registers
//! as DSI packets (xiaozhi's `boards/lilygo/t-display-p4/hi8561_driver.cc`, whose init table it
//! sends), the picture as the SoC's stream. The model is `dcs::Panel` taking the stream; the vendor
//! registers are kept without effect. xiaozhi's driver reads nothing back; RDDID is unknown and
//! reads as zeros. The touch half (I2C 0x68, 32-bit register addresses) is not modelled.
use super::{Interface, PanelSpec};

pub const HI8561_540X1168: PanelSpec = PanelSpec { interface: Interface::Dsi, ..PanelSpec::dcs("HI8561", 540, 1168, [0, 0, 0]) };
pub const SPECS: &[PanelSpec] = &[HI8561_540X1168];
