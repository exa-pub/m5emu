//! Zectrix's devices, one module per family. Each family's directory holds its code (the parts on
//! pins and the wiring) and its README.
use board_kit::Device;

pub mod s3_epaper_4_2;

/// Every Zectrix device the emulator knows.
pub fn devices() -> Vec<Device> {
    let mut v = Vec::new();
    v.extend(s3_epaper_4_2::devices());
    v
}
