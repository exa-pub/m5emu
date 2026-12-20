//! Onju's devices, one module per family. Each family's directory holds its code (the parts on
//! pins and the wiring) and its README.
use board_kit::Device;

pub mod onju_voice;

/// Every Onju device the emulator knows.
pub fn devices() -> Vec<Device> { board_kit::data_family!("onju_voice", onju_voice::HOOKS) }
