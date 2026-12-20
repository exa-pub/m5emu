//! WK's (维控智能) devices, one module per family. Each family's directory holds its code (the
//! parts on pins and the wiring) and its README.
use board_kit::Device;

/// Every WK device the emulator knows.
pub fn devices() -> Vec<Device> {
    let mut v = Vec::new();
    v.extend(board_kit::data_family!("esp32_s3_dev"));
    v
}
