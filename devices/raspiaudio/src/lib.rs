//! RaspiAudio's devices, one module per family. Each family's directory holds its code (the parts
//! on pins and the wiring) and its README; some directories here only document a board.
use board_kit::Device;

pub mod muse_luxe;
pub mod muse_proto;

/// Every RaspiAudio device the emulator knows.
pub fn devices() -> Vec<Device> {
    let mut v = Vec::new();
    v.extend(muse_luxe::devices());
    v.extend(muse_proto::devices());
    v
}
