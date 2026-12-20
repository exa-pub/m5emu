//! Kevin's devices, one module per family. Each family's directory holds its code (the parts
//! on pins and the wiring) and its README; some directories here only document a board.
use board_kit::Device;


/// Every Kevin device the emulator knows.
pub fn devices() -> Vec<Device> {
    let mut v = Vec::new();
    v.extend(board_kit::data_family!("box_1"));
    v.extend(board_kit::data_family!("box_2"));
    v.extend(board_kit::data_family!("sp_dev"));
    v.extend(board_kit::data_family!("kevin_c3"));
    v.extend(board_kit::data_family!("yuying_313lcd"));
    v
}
