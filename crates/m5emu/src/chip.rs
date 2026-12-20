//! What the run loop needs to know of each SoC beyond `esp_soc::Soc`: how to build its machine
//! from a device's description, and how its timing model is switched on. Everything else the
//! run loop does is `esp_soc::Machine` and the same for every chip. A new SoC is a crate under
//! `crates/soc`, an `impl Chip` here and an arm in `main.rs`'s `run`.
use board_kit::{Board, ChipInfo};
use esp_soc::{Machine, Soc, SocBus as _};

pub trait Chip: Soc + Sized + 'static {
    /// I2C controllers the chip has: every chip on a board's I2C bus answers each of them.
    const I2C_CONTROLLERS: u8;
    /// Where the mask ROM's code is: addresses outside are only disassembled once an
    /// application is mapped.
    const ROM_CODE: std::ops::Range<u32>;
    /// The machine with the device's flash and PSRAM, its package in the eFuses, and its board.
    fn machine(mac: [u8; 6], chip: &ChipInfo, board: Board) -> Result<Machine<Self>, String>;
    /// The approximate timing model: what control flow and memory cost besides one cycle per
    /// instruction. Called before the first instruction and after every reboot (`first` false),
    /// for what a reboot resets.
    fn realistic_timing(m: &mut Machine<Self>, first: bool) -> Result<(), String>;
    /// Put a co-processor on the chip's SD host (`esp_soc::coproc`).
    fn attach_coprocessor(_m: &mut Machine<Self>, _cp: Box<dyn esp_soc::coproc::Coprocessor>, _card: Box<dyn esp_periph::sdmmc::SdCard + Send>,
                          _w: &esp_soc::coproc::CoprocessorWiring) -> Result<(), String> {
        Err(format!("the {} model has no SD host for a co-processor", Self::NAME))
    }
}

fn sized(mb: u32) -> usize { (mb as usize) << 20 }

impl Chip for esp32::Esp32 {
    const I2C_CONTROLLERS: u8 = 2;
    const ROM_CODE: std::ops::Range<u32> = 0x4000_0000..0x400c_2000;
    fn machine(mac: [u8; 6], chip: &ChipInfo, mut board: Board) -> Result<Machine<Self>, String> {
        let package = esp32::package_code(&chip.package).ok_or_else(|| format!("unknown ESP32 package {}", chip.package))?;
        board.i2c_controllers = Self::I2C_CONTROLLERS;
        let mut m = esp32::machine_with(mac, esp32::ChipConfig { flash_bytes: sized(chip.flash_mb), psram_bytes: sized(chip.psram_mb), package });
        m.bus.set_board(Box::new(board));
        Ok(m)
    }
    fn realistic_timing(m: &mut Machine<Self>, first: bool) -> Result<(), String> {
        // one cycle per instruction plus what the CPU core charges for control flow and what the
        // bus charges for misses of the external-memory cache
        if first {
            m.set_approximate_jit_timing(1, 64)?;
            m.bus.ext_cache = Some(esp32::cache::ExtCache::new());
        }
        for core in &mut m.cores { core.price_control = true; }
        Ok(())
    }
}

impl Chip for esp32s3::S3 {
    const I2C_CONTROLLERS: u8 = 2;
    const ROM_CODE: std::ops::Range<u32> = 0x4000_0000..0x4006_0000;
    fn machine(mac: [u8; 6], chip: &ChipInfo, mut board: Board) -> Result<Machine<Self>, String> {
        board.i2c_controllers = Self::I2C_CONTROLLERS;
        let mut m = esp32s3::machine(mac);
        m.bus.set_flash_size(sized(chip.flash_mb));
        m.bus.set_psram_size(sized(chip.psram_mb))?;
        m.bus.set_psram_mode(chip.psram_mode()?);
        if let Some(id) = &chip.flash_id {
            let v = u32::from_str_radix(id, 16).map_err(|_| format!("flash_id {id}: not a hex JEDEC ID"))?;
            m.bus.set_flash_id([(v >> 16) as u8, (v >> 8) as u8, v as u8]);
        }
        match chip.flash.as_deref() {
            None | Some("quad") => {}
            Some("octal") => m.bus.set_flash_octal(),
            Some(other) => return Err(format!("chip.flash {other:?}: quad or octal")),
        }
        m.bus.board = Box::new(board);
        m.bus.clear_i2c_devices();
        m.bus.attach_board_devices();
        m.bus.sync_board_analog();
        Ok(m)
    }
    /// Control flow is priced as on the classic ESP32; misses of the ICache and the DCache cost
    /// what the bus derives from the cache and SPI0 registers (`esp32s3::cache`).
    fn realistic_timing(m: &mut Machine<Self>, first: bool) -> Result<(), String> {
        if first {
            m.set_approximate_jit_timing(1, 64)?;
            m.bus.enable_cache_model();
        }
        // a non-zero fill turns fetch pricing on; the price itself is the bus's
        for core in &mut m.cores { core.price_control = true; core.icache_fill = 1; }
        Ok(())
    }
}

/// The power-on reset cause, the same number on every chip.
pub const RST_POWERON: u32 = 1;

/// The RISC-V chips: one core, no PSRAM, timing one cycle per instruction.
macro_rules! riscv_chip {
    ($soc:ty, $krate:ident, $rom:expr) => {
        impl Chip for $soc {
            const I2C_CONTROLLERS: u8 = 1;
            const ROM_CODE: std::ops::Range<u32> = $rom;
            fn machine(mac: [u8; 6], chip: &ChipInfo, mut board: Board) -> Result<Machine<Self>, String> {
                if chip.psram_mb != 0 { return Err(format!("the {} has no PSRAM interface", <$soc as Soc>::NAME)); }
                board.i2c_controllers = Self::I2C_CONTROLLERS;
                let mut m = $krate::machine(mac, sized(chip.flash_mb));
                m.bus.set_flash_size(sized(chip.flash_mb));       // the JEDEC capacity follows the size
                m.bus.board = Box::new(board);
                m.bus.attach_board_devices();
        m.bus.sync_board_analog();
                Ok(m)
            }
            fn realistic_timing(_m: &mut Machine<Self>, _first: bool) -> Result<(), String> { Ok(()) }
        }
    };
}
riscv_chip!(esp32c3::C3, esp32c3, 0x4000_0000..0x4006_0000);
riscv_chip!(esp32c6::C6, esp32c6, 0x4000_0000..0x4005_0000);

/// The C5: the C6's shape with a CLIC and in-package PSRAM behind the same MMU as the flash.
/// Timing is one cycle per instruction.
impl Chip for esp32c5::C5 {
    const I2C_CONTROLLERS: u8 = 1;
    const ROM_CODE: std::ops::Range<u32> = 0x4000_0000..0x4005_0000;
    fn machine(mac: [u8; 6], chip: &ChipInfo, mut board: Board) -> Result<Machine<Self>, String> {
        board.i2c_controllers = Self::I2C_CONTROLLERS;
        let mut m = esp32c5::machine(mac, sized(chip.flash_mb), 0);
        m.bus.set_flash_size(sized(chip.flash_mb));
        m.bus.set_psram_size(sized(chip.psram_mb))?;
        m.bus.board = Box::new(board);
        m.bus.attach_board_devices();
        m.bus.sync_board_analog();
        Ok(m)
    }
    fn realistic_timing(_m: &mut Machine<Self>, _first: bool) -> Result<(), String> { Ok(()) }
}

/// The P4 (before v3 and v3): two cores, flash and PSRAM behind their own MMUs; one cycle per
/// instruction.
impl<const V3: bool> Chip for esp32p4::P4Chip<V3> {
    const I2C_CONTROLLERS: u8 = 2;
    const ROM_CODE: std::ops::Range<u32> = 0x4FC0_0000..0x4FC2_0000;
    fn machine(mac: [u8; 6], chip: &ChipInfo, mut board: Board) -> Result<Machine<Self>, String> {
        board.i2c_controllers = Self::I2C_CONTROLLERS;
        let mut m = esp32p4::machine::<V3>(mac, sized(chip.flash_mb), 0);
        m.bus.set_flash_size(sized(chip.flash_mb));
        m.bus.set_psram_size(sized(chip.psram_mb))?;
        if let Some(id) = &chip.flash_id {
            let v = u32::from_str_radix(id, 16).map_err(|_| format!("flash_id {id}: not a hex JEDEC ID"))?;
            m.bus.set_flash_id([(v >> 16) as u8, (v >> 8) as u8, v as u8]);
        }
        m.bus.board = Box::new(board);
        m.bus.attach_board_devices();
        m.bus.sync_board_analog();
        Ok(m)
    }
    fn attach_coprocessor(m: &mut Machine<Self>, cp: Box<dyn esp_soc::coproc::Coprocessor>, card: Box<dyn esp_periph::sdmmc::SdCard + Send>,
                          w: &esp_soc::coproc::CoprocessorWiring) -> Result<(), String> {
        m.bus.attach_coprocessor(cp, card, w.sdio_slot, w.enable_pin);
        Ok(())
    }
    fn realistic_timing(_m: &mut Machine<Self>, _first: bool) -> Result<(), String> { Ok(()) }
}

/// The S31: the P4's design at the S31's addresses; one cycle per instruction.
impl Chip for esp32s31::S31 {
    const I2C_CONTROLLERS: u8 = 2;
    const ROM_CODE: std::ops::Range<u32> = 0x2F80_0000..0x2F85_0000;
    fn machine(mac: [u8; 6], chip: &ChipInfo, mut board: Board) -> Result<Machine<Self>, String> {
        board.i2c_controllers = Self::I2C_CONTROLLERS;
        let mut m = esp32s31::machine(mac, sized(chip.flash_mb), 0);
        m.bus.set_flash_size(sized(chip.flash_mb));
        m.bus.set_psram_size(sized(chip.psram_mb))?;
        if let Some(id) = &chip.flash_id {
            let v = u32::from_str_radix(id, 16).map_err(|_| format!("flash_id {id}: not a hex JEDEC ID"))?;
            m.bus.set_flash_id([(v >> 16) as u8, (v >> 8) as u8, v as u8]);
        }
        if let Some(hex) = &chip.efuse_user_data { m.bus.set_efuse_user_data(&user_data(hex)?); }
        m.bus.board = Box::new(board);
        m.bus.attach_board_devices();
        Ok(m)
    }
    fn realistic_timing(_m: &mut Machine<Self>, _first: bool) -> Result<(), String> { Ok(()) }
}

/// The bytes of `efuse_user_data` (hex, at most the block's 32).
fn user_data(hex: &str) -> Result<Vec<u8>, String> {
    if hex.len() % 2 != 0 || hex.len() > 64 { return Err(format!("efuse_user_data {hex}: not up to 32 bytes of hex")); }
    (0..hex.len()).step_by(2).map(|i| u8::from_str_radix(&hex[i..i + 2], 16).map_err(|_| format!("efuse_user_data {hex}: not hex"))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn info(soc: &str, psram_mb: u32) -> ChipInfo { ChipInfo { soc: soc.into(), package: String::new(), module: None, flash_mb: 4, psram_mb, psram: None, flash: None, flash_id: None, efuse_user_data: None } }
    fn board() -> Board { (crate::devices::find("cores3").unwrap().build)() }

    #[test]
    fn every_chip_builds_a_machine_with_a_board() {
        assert!(<esp32s3::S3 as Chip>::machine([0; 6], &info("esp32s3", 2), board()).is_ok());
        assert!(<esp32c3::C3 as Chip>::machine([0; 6], &info("esp32c3", 0), board()).is_ok());
        assert!(<esp32c6::C6 as Chip>::machine([0; 6], &info("esp32c6", 0), board()).is_ok());
        assert!(<esp32s31::S31 as Chip>::machine([0; 6], &info("esp32s31", 16), board()).is_ok());
        assert!(<esp32c5::C5 as Chip>::machine([0; 6], &info("esp32c5", 8), board()).is_ok());
        assert!(<esp32p4::P4 as Chip>::machine([0; 6], &info("esp32p4", 32), board()).is_ok());
        assert!(<esp32c3::C3 as Chip>::machine([0; 6], &info("esp32c3", 2), board()).is_err());
    }
}
