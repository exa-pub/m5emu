//! CHD's devices, one module per family. Each family's directory holds its code (the parts on
//! pins and the wiring) and its README; some directories here only document a board.
use board_kit::Device;

pub mod esp32_s3_box;
pub mod esp32_s3_eye;

/// Every CHD device the emulator knows.
pub fn devices() -> Vec<Device> {
    let mut v = Vec::new();
    v.extend(esp32_s3_box::devices());
    v.extend(esp32_s3_eye::devices());
    v
}
