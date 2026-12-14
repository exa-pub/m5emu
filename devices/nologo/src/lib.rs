//! Nologo's (无名科技) devices, one module per family. Each family's directory holds its code (the parts
//! on pins and the wiring) and its README; some directories here only document a board.
use board_kit::Device;

pub mod xingzhi_cube;
pub mod xingzhi_abs_2_0;
pub mod xingzhi_metal_1_54;

/// Every Nologo device the emulator knows.
pub fn devices() -> Vec<Device> {
    let mut v = Vec::new();
    v.extend(xingzhi_metal_1_54::devices());
    v.extend(xingzhi_abs_2_0::devices());
    v.extend(xingzhi_cube::devices());
    v
}
