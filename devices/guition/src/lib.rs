//! Guition's devices, one module per family. Each family's directory holds its code (the parts
//! on pins and the wiring) and its README; some directories here only document a board.
use board_kit::Device;

pub mod jc1060p470;
pub mod jc3636k718c;
pub mod jc4827w543;
pub mod jc4880p443;
pub mod taiji_pi_s3;

/// Every Guition device the emulator knows.
pub fn devices() -> Vec<Device> {
    let mut v = Vec::new();
    v.extend(jc4827w543::devices());
    v.extend(jc1060p470::devices());
    v.extend(jc4880p443::devices());
    v.extend(jc3636k718c::devices());
    v.extend(taiji_pi_s3::devices());
    v
}
