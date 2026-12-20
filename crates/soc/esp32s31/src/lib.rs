//! ESP32-S31: two RV32IMAFC HP cores with a CLIC each, 512 KB of HP SRAM, 32 KB of LP RAM, and
//! flash and PSRAM through two 64 MB cache windows, each behind its own 1024-entry MMU. The design
//! is the ESP32-P4's (`esp32p4`), whose models this crate places at the S31's addresses: register
//! bases from ESP-IDF `components/soc/esp32s31/register/soc/reg_base.h`, memory from
//! `include/soc/soc.h` and `ext_mem_defs.h`, interrupt sources from `include/soc/interrupts.h`
//! (esp-idf 2ef4b3a9).
//!
//! CPU: two HP cores like the P4's, RV32IMAFC (the ROM's `Tag_RISCV_arch`:
//! `rv32i2p1_m2p0_a2p1_f2p2_c2p0_zicsr2p0_zifencei2p0`) with Zc* (`SOC_CPU_HAS_ZC_EXTENSIONS`),
//! Zba/Zbb/Zbs, the FPU, hardware loops and PIE v3 (`SOC_CPU_HAS_FPU`, `_HWLOOP`, `_PIE`,
//! `soc_caps.h`), the FPU and PIE enabled lazily through `EXT_ILL` as on the P4. PIE v3
//! (`xespv3p0`) carries the same operands per instruction name as the P4's v2p2, so the P4's
//! semantics apply; v3-only names stop the machine with their name. The CLIC (`soc/clic_reg.h`,
//! NLBITS 3) is at 0x1080_0000, where the P4's is at 0x2080_0000. Core 1 is held until the app
//! releases it through `HP_SYS_CLKRST_HPCORE1_CTRL0` (`soc.rs`).
pub mod bus;
mod i2s;
mod lcd;
mod wifi;
pub mod periph;
pub mod soc;

pub use esp_soc::Stop;
pub use soc::{machine, Machine, S31};
