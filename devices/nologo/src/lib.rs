//! Nologo's (无名科技) devices, one module per family. Each family's directory holds its code (the parts
//! on pins and the wiring) and its README; some directories here only document a board.
use board_kit::Device;

/// Every Nologo device the emulator knows.
pub fn devices() -> Vec<Device> {
    let mut v = Vec::new();
    v.extend(board_kit::data_family!("xingzhi_metal_1_54"));
    v.extend(board_kit::data_family!("xingzhi_abs_2_0"));
    v.extend(board_kit::data_family!("xingzhi_cube"));
    v
}
