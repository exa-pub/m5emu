//! CyberAI's devices, one module per family. Each family's directory holds its code (the parts
//! on pins and the wiring) and its README.
use board_kit::Device;

pub mod vocat;

/// Every CyberAI device the emulator knows.
pub fn devices() -> Vec<Device> { vocat::devices() }
