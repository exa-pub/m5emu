//! CyberAI's devices, one directory per family: its `device.toml` (the parts on pins and the
//! wiring, built by `board_kit::data_family!`, with the hooks of its `mod.rs`) and its README.
use board_kit::Device;

pub mod vocat;

/// Every CyberAI device the emulator knows.
pub fn devices() -> Vec<Device> { board_kit::data_family!("vocat", vocat::HOOKS) }
