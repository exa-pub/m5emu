//! DFRobot's devices, one directory per family: its `device.toml` (the parts on pins, the wiring,
//! the description) and its README; the boards are built from that data.
use board_kit::Device;


/// Every DFRobot device the emulator knows.
pub fn devices() -> Vec<Device> {
    let mut v = Vec::new();
    v.extend(board_kit::data_family!("esp32_s3_ai_camera"));
    v.extend(board_kit::data_family!("unihiker_k10"));
    v
}
