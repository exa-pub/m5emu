//! DIY's devices, one module per family. Each family's directory holds its code (the parts
//! on pins and the wiring) and its README; some directories here only document a board.
use board_kit::Device;

pub mod bread_compact_esp32;
pub mod bread_compact_esp32_s3;
pub mod otto_robot;
pub mod electronbot;

/// Every DIY device the emulator knows.
pub fn devices() -> Vec<Device> {
    let mut v = Vec::new();
    v.extend(electronbot::devices());
    v.extend(otto_robot::devices());
    v.extend(bread_compact_esp32_s3::devices());
    v.extend(bread_compact_esp32::devices());
    v
}
