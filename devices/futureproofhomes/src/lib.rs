//! FutureProofHomes' devices, one directory per family.
use board_kit::Device;

/// Every FutureProofHomes device the emulator knows.
pub fn devices() -> Vec<Device> { board_kit::data_family!("satellite1") }
