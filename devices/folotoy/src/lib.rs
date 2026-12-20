//! FoloToy's devices, one directory per family: its `device.toml` (the parts on pins and the
//! wiring, built by `board_kit::data_family!`) and its README.
use board_kit::Device;

/// Every FoloToy device the emulator knows.
pub fn devices() -> Vec<Device> { board_kit::data_family!("ai_passport") }
