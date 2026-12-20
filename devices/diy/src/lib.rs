//! DIY's devices, one module per family. Each family's directory holds its code (the parts
//! on pins and the wiring) and its README; some directories here only document a board.
use board_kit::Device;

/// Every DIY device the emulator knows.
pub fn devices() -> Vec<Device> {
    let mut v = Vec::new();
    v.extend(board_kit::data_family!("electronbot"));
    v.extend(board_kit::data_family!("otto_robot"));
    v.extend(board_kit::data_family!("bread_compact_esp32_s3"));
    v.extend(board_kit::data_family!("bread_compact_esp32"));
    v
}
