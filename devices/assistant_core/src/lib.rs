//! Assistant Core's devices (boxes of a Vietnamese OEM sold under several names), one directory
//! per family: its `device.toml` (the parts on pins and the wiring, built by
//! `board_kit::data_family!`) and its README.
use board_kit::Device;

/// Every Assistant Core device the emulator knows.
pub fn devices() -> Vec<Device> {
    let mut v = Vec::new();
    v.extend(board_kit::data_family!("box_1_83_2mic"));
    v.extend(board_kit::data_family!("box_2_0_touch"));
    v
}
