//! Wireless-Tag's devices, one module per family.
use board_kit::Device;

pub mod wtp4c5mp07s;

/// Every Wireless-Tag device the emulator knows.
pub fn devices() -> Vec<Device> { wtp4c5mp07s::devices() }
