//! GenjuTech's devices, one module per family. Each family's directory holds its code (the parts
//! on pins and the wiring) and its README; some directories here only document a board.
use board_kit::Device;

pub mod s3_1_54_tft;

/// Every GenjuTech device the emulator knows.
pub fn devices() -> Vec<Device> {
    let mut v = Vec::new();
    v.extend(s3_1_54_tft::devices());
    v
}
