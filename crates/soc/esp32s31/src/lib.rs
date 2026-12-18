//! ESP32-S31: two RV32IMAFC HP cores with a CLIC each, 512 KB of HP SRAM, 32 KB of LP RAM, and
//! flash and PSRAM through two 64 MB cache windows, each behind its own 1024-entry MMU. The design
//! is the ESP32-P4's (`esp32p4`), whose models this crate places at the S31's addresses: register
//! bases from ESP-IDF `components/soc/esp32s31/register/soc/reg_base.h`, memory from
//! `include/soc/soc.h` and `ext_mem_defs.h`, interrupt sources from `include/soc/interrupts.h`
//! (esp-idf 2ef4b3a9). See this crate's README.
pub mod bus;
mod i2s;
mod lcd;
mod wifi;
pub mod periph;
pub mod soc;

pub use esp_soc::Stop;
pub use soc::{machine, Machine, S31};
