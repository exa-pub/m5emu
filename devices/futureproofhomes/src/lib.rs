//! FutureProofHomes' devices, one module per family. Each family's directory holds its code (the
//! parts on pins and the wiring) and its README.
use board_kit::Device;

pub mod satellite1;

/// Every FutureProofHomes device the emulator knows.
pub fn devices() -> Vec<Device> {
    let mut v = Vec::new();
    v.extend(satellite1::devices());
    v
}
