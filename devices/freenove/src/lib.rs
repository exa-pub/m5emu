//! Freenove's devices, one module per family. Each family's directory holds its code (the parts
//! on pins and the wiring) and its README; some directories here only document a board.
use board_kit::Device;

pub mod media_kit_1_14;
pub mod media_kit_3_5;

/// Every Freenove device the emulator knows.
pub fn devices() -> Vec<Device> {
    let mut v = Vec::new();
    v.extend(media_kit_1_14::devices());
    v.extend(media_kit_3_5::devices());
    v
}
