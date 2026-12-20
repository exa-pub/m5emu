//! Boards of qebabe's xiaozhi fork, one module per family. Each family's directory holds its code
//! (the parts on pins and the wiring) and its README.
use board_kit::Device;

/// Every qebabe device the emulator knows.
pub fn devices() -> Vec<Device> { board_kit::data_family!("xiaoche") }
