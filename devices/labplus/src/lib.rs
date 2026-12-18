//! Labplus's devices, one module per family. Each family's directory holds its code (the parts
//! on pins and the wiring) and its README.
use board_kit::Device;

pub mod ledong_v2;
pub mod mpython_v3;

/// Every Labplus device the emulator knows.
pub fn devices() -> Vec<Device> {
    let mut v = Vec::new();
    v.extend(mpython_v3::devices());
    v.extend(ledong_v2::devices());
    v
}
