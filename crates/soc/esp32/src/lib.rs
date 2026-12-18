//! The classic ESP32: two Xtensa LX6 cores at 240 MHz, 520 KiB of internal SRAM, the 448 KiB
//! mask ROM, external SPI flash and PSRAM behind the cache MMU, and the first generation of
//! Espressif peripherals — DPORT with the interrupt matrix, SPI with its own DMA, I2S with its
//! own DMA, the timer groups with the LAC timer, RTC_CNTL, and the WiFi MAC.
//!
//! The machine around it (scheduler, device time, loaders, console) is `esp_soc::Machine`; the
//! CPU core is the `xtensa-lx7` crate in its LX6 configuration.
pub mod btdm;
pub mod bus;
pub mod cache;
pub mod crypto;
pub mod frc;
pub mod i2c;
pub mod i2s;
pub mod ledc;
pub mod periph;
pub mod pinaudio;
pub mod rmt;
pub mod soc;
pub mod spi;
pub mod timg;

pub use esp_soc::Stop;
pub use world::{net, net::nat, wifi};
pub use soc::{machine, machine_with, package_code, ChipConfig, Esp32, Machine};
