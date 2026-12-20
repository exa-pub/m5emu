//! Guition's devices, one module per family. Each family's directory holds its code (the parts
//! on pins and the wiring) and its README; some directories here only document a board.
use board_kit::Device;

/// Every Guition device the emulator knows.
pub fn devices() -> Vec<Device> {
    let mut v = Vec::new();
    v.extend(board_kit::data_family!("jc4827w543"));
    v.extend(board_kit::data_family!("jc1060p470"));
    v.extend(board_kit::data_family!("jc4880p443"));
    v.extend(board_kit::data_family!("jc3636k718c"));
    v.extend(board_kit::data_family!("taiji_pi_s3"));
    v
}
