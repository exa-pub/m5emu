//! LCDWIKI's devices, one module per family. Each family's directory holds its code (the parts
//! on pins and the wiring) and its README; some directories here only document a board.
use board_kit::Device;

pub mod es3c28p;
pub mod es3c35p;
pub mod es3c40p;

/// Every LCDWIKI device the emulator knows.
pub fn devices() -> Vec<Device> {
    let mut v = Vec::new();
    v.extend(es3c28p::devices());
    v.extend(es3c35p::devices());
    v.extend(es3c40p::devices());
    v
}
