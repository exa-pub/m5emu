//! ESP32-P4: two RV32IMAFC HP cores, each with its own CLIC, 768 KB of L2MEM, 8 KB of TCM,
//! 32 KB of LP RAM, and flash and PSRAM through two 64 MB cache windows, each with its own MMU.
//! Register offsets are from ESP-IDF `components/soc/esp32p4/register/hw_ver1` (silicon before
//! v3) and `include/soc` (esp-idf 2ef4b3a9). The CLIC and the MSPI status quirk are the C5's
//! models; UART, USB-Serial/JTAG, systimer, timer groups, SPI and the eFuse controller are the
//! shared ones (their register offsets compared header by header with the C5's).
//!
//! CPU: two HP cores, RV32IMAFC (the ROMs' `Tag_RISCV_arch` is `rv32i2p0_m2p0_a2p0_f2p0_c2p0`)
//! with Zca/Zcb/Zcf/Zcmp/Zcmt (`SOC_CPU_HAS_ZC_EXTENSIONS`), the custom Xesppie SIMD unit and
//! Xesploop hardware loops (`SOC_CPU_HAS_PIE`, `SOC_CPU_HAS_HWLOOP`, `soc_caps.h` lines
//! 183-214), and Zba/Zbb/Zbs on v3. FP state follows `mstatus.FS`; PIE and the loops have
//! Espressif CSRs that enable them (`CSR_PIE_STATE_REG` 0x7F2, `CSR_HWLP_STATE_REG` 0x7F1, loop
//! registers 0x7C6..0x7CB, `components/riscv/include/riscv/csr_pie.h`, `csr_hwlp.h`): FreeRTOS
//! turns each off per task and saves it lazily on the illegal-instruction trap, whose cause the
//! `EXT_ILL` CSR gives, so the core traps while a unit is off. The instructions are `riscv-rv32`'s
//! (PIE in its `pie.rs`). An LP core (RV32IMAC) runs only what ULP programs load into LP RAM; it
//! is not modelled.
//!
//! Interrupts: a CLIC per HP core (`soc/clic_reg.h`, NLBITS 3, 0x2080_0000, each core reaching
//! its own there), behind an interrupt matrix per core (`DR_REG_INTERRUPT_CORE0_BASE`
//! 0x500D_6000, core 1 at +0x800) that routes about 130 sources (`soc/interrupts.h`) to CLIC
//! lines 16..47. The C5's CLIC model (levels, thresholds, hardware vectors) applies unchanged; the
//! core side is `riscv_rv32::Cpu::clic`, with the older CLIC of silicon before v3 (`soc.rs`).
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
