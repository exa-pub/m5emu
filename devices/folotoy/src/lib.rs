//! FoloToy's devices, one module per family. Each family's directory holds its code (the parts
//! on pins and the wiring) and its README.
use board_kit::Device;

pub mod ai_passport;

/// Every FoloToy device the emulator knows.
pub fn devices() -> Vec<Device> { ai_passport::devices() }
