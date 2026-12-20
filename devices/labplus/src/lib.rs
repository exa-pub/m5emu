//! Labplus's devices, one directory per family: its `device.toml` (the parts on pins and the
//! wiring, built by `board_kit::data_family!`) and its README.
use board_kit::Device;

/// Every Labplus device the emulator knows.
pub fn devices() -> Vec<Device> {
    let mut v = Vec::new();
    v.extend(board_kit::data_family!("mpython_v3"));
    v.extend(board_kit::data_family!("ledong_v2"));
    v
}
