//! Kevin's devices, one module per family. Each family's directory holds its code (the parts
//! on pins and the wiring) and its README; some directories here only document a board.
use board_kit::Device;

pub mod box_1;
pub mod box_2;

/// Every Kevin device the emulator knows.
pub fn devices() -> Vec<Device> {
    let mut v = Vec::new();
    v.extend(box_1::devices());
    v.extend(box_2::devices());
    v.extend(board_kit::data_family!("sp_dev"));
    v.extend(board_kit::data_family!("kevin_c3"));
    v.extend(board_kit::data_family!("yuying_313lcd"));
    v
}
