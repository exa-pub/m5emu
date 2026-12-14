//! LilyGO's devices, one module per family. Each family's directory holds its code (the parts
//! on pins and the wiring) and its README; most directories here only document a board.
use board_kit::Device;

pub mod t_cameraplus_s3;

/// Every LilyGO device the emulator knows.
pub fn devices() -> Vec<Device> {
    let mut v = Vec::new();
    v.extend(t_cameraplus_s3::devices());
    v
}
