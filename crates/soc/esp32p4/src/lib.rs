//! ESP32-P4: two RV32IMAFC HP cores, each with its own CLIC, 768 KB of L2MEM, 8 KB of TCM,
//! 32 KB of LP RAM, and flash and PSRAM through two 64 MB cache windows, each with its own MMU.
//! The design is in this crate's README. Register offsets are from ESP-IDF
//! `components/soc/esp32p4/register/hw_ver1` (silicon before v3) and `include/soc` (esp-idf
//! 2ef4b3a9). The CLIC and the MSPI status quirk are the C5's models; UART, USB-Serial/JTAG,
//! systimer, timer groups, SPI and the eFuse controller are the shared ones (their register
//! offsets compared header by header with the C5's).
pub mod bus;
pub mod periph;
pub mod dsi;
pub mod csi;
pub mod dma2d;
pub mod ppa;
mod i2s;
pub mod soc;

pub use esp_soc::Stop;
pub use soc::{machine, Machine, P4, P4Chip, P4X};
