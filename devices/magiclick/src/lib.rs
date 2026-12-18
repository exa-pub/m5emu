//! MagiClick's devices, one module per family. Each family's directory holds its code (the parts
//! on pins and the wiring) and its README; some directories here only document a board.
use board_kit::Device;

pub mod magiclick_2p4;
pub mod magiclick_2p5;
pub mod magiclick_c3;

/// Every MagiClick device the emulator knows.
pub fn devices() -> Vec<Device> {
    let mut v = Vec::new();
    v.extend(magiclick_2p4::devices());
    v.extend(magiclick_2p5::devices());
    v.extend(magiclick_c3::devices());
    v
}
