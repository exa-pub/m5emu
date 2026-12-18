//! DFRobot's devices, one module per family. Each family's directory holds its code (the parts
//! on pins and the wiring) and its README; some directories here only document a board.
use board_kit::Device;

pub mod esp32_s3_ai_camera;
pub mod unihiker_k10;

/// Every DFRobot device the emulator knows.
pub fn devices() -> Vec<Device> {
    let mut v = Vec::new();
    v.extend(esp32_s3_ai_camera::devices());
    v.extend(unihiker_k10::devices());
    v
}
