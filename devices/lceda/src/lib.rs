//! LCEDA's devices, one module per family. Each family's directory holds its code (the parts
//! on pins and the wiring) and its README; some directories here only document a board.
use board_kit::Device;

pub mod eda_super_bear;
pub mod eda_robot_pro;
pub mod eda_tv_pro;

/// Every LCEDA device the emulator knows.
pub fn devices() -> Vec<Device> {
    let mut v = Vec::new();
    v.extend(eda_robot_pro::devices());
    v.extend(eda_super_bear::devices());
    v.extend(eda_tv_pro::devices());
    v
}
