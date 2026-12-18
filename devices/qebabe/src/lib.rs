//! Boards of qebabe's xiaozhi fork, one module per family. Each family's directory holds its code
//! (the parts on pins and the wiring) and its README.
use board_kit::Device;

pub mod xiaoche;

/// Every qebabe device the emulator knows.
pub fn devices() -> Vec<Device> { xiaoche::devices() }
