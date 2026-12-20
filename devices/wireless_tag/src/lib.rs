//! Wireless-Tag's devices, one directory per family.
use board_kit::Device;

/// Every Wireless-Tag device the emulator knows.
pub fn devices() -> Vec<Device> { board_kit::data_family!("wtp4c5mp07s") }
