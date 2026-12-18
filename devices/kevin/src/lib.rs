//! Kevin's devices, one module per family. Each family's directory holds its code (the parts
//! on pins and the wiring) and its README; some directories here only document a board.
use board_kit::Device;

pub mod kevin_c3;
pub mod sp_dev;
pub mod box_1;
pub mod box_2;
pub mod yuying_313lcd;

/// Every Kevin device the emulator knows.
pub fn devices() -> Vec<Device> {
    let mut v = Vec::new();
    v.extend(box_1::devices());
    v.extend(box_2::devices());
    v.extend(sp_dev::devices());
    v.extend(kevin_c3::devices());
    v.extend(yuying_313lcd::devices());
    v
}
