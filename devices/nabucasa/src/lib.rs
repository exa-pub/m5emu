//! Nabu Casa's devices, one module per family. Each family's directory holds its code (the parts
//! on pins and the wiring) and its README.
use board_kit::Device;

pub mod home_assistant_voice_pe;

/// Every Nabu Casa device the emulator knows.
pub fn devices() -> Vec<Device> {
    let mut v = Vec::new();
    v.extend(home_assistant_voice_pe::devices());
    v
}
