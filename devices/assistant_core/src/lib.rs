//! Assistant Core's devices (boxes of a Vietnamese OEM sold under several names), one module per
//! family. Each family's directory holds its code (the parts on pins and the wiring) and its
//! README.
use board_kit::Device;

pub mod box_1_83_2mic;
pub mod box_2_0_touch;

/// Every Assistant Core device the emulator knows.
pub fn devices() -> Vec<Device> {
    let mut v = Vec::new();
    v.extend(box_1_83_2mic::devices());
    v.extend(box_2_0_touch::devices());
    v
}
