//! Nabu Casa's devices, one directory per family.
use board_kit::Device;

/// Every Nabu Casa device the emulator knows.
pub fn devices() -> Vec<Device> { board_kit::data_family!("home_assistant_voice_pe") }
