//! Freenove's devices, one directory per family: its `device.toml`
//! (the parts on pins and the wiring, built by `board_kit::data_family!`) and its README;
//! some directories here only document a board.
use board_kit::Device;

/// Every Freenove device the emulator knows.
pub fn devices() -> Vec<Device> {
    let mut v = Vec::new();
    v.extend(board_kit::data_family!("media_kit_1_14"));
    v.extend(board_kit::data_family!("media_kit_3_5"));
    v
}
