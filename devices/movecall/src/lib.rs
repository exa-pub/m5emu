//! Movecall's devices, one module per family. Each family's directory holds its code (the parts
//! on pins and the wiring) and its README; some directories here only document a board.
use board_kit::Device;

pub mod cuican;
pub mod moji2;

/// Every Movecall device the emulator knows.
pub fn devices() -> Vec<Device> {
    let mut v = Vec::new();
    v.extend(board_kit::data_family!("moji"));
    v.extend(moji2::devices());
    v.extend(cuican::devices());
    v
}
