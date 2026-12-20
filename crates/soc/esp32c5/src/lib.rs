//! ESP32-C5: one RV32IMAC core at up to 240 MHz behind a CLIC, 384 KB of HP SRAM, 16 KB of LP
//! SRAM, and one 32 MB cache window that a 512-entry MMU fills with flash or PSRAM pages.
//!
//! Most digital blocks are the C6's IP at the C6's addresses (UART, USB-Serial/JTAG, systimer,
//! timer groups, SPI flash controller, the LP always-on blocks), so their models come from
//! `esp-periph` and `esp32c6`. What differs is modelled here: the CLIC that replaces the C6's
//! PLIC/INTPRI (the core takes its interrupts with levels and hardware vectors, see
//! `riscv_rv32::state::clic_irq`), the interrupt matrix that routes 84 sources onto 48 CLIC
//! lines, the GPIO matrix's new register layout, the cache controller, PCR's clock fields, the
//! analog I2C master and the eFuse block's chip-revision fields (and its PSRAM capacity).
//! The interrupt matrix's routes are 6 bits wide. GP-SPI2 uses the AHB DMA, whose descriptor
//! addresses are registers of their own; I2S0 (`i2s.rs`) and LEDC take their clocks from PCR.
pub mod bus;
pub mod bt;
mod i2s;
pub mod modem;
mod wifi;
pub mod periph;
pub mod soc;

pub use esp_soc::Stop;
pub use soc::{machine, Machine, C5};
