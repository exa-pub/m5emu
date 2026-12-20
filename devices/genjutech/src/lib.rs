//! GenjuTech's devices, one directory per family: its `device.toml`
//! (the parts on pins and the wiring, built by `board_kit::data_family!`) and its README;
//! some directories here only document a board.
use board_kit::Device;

/// Every GenjuTech device the emulator knows.
pub fn devices() -> Vec<Device> {
    let mut v = Vec::new();
    v.extend(board_kit::data_family!("s3_1_54_tft"));
    v
}
