//! Seeed Studio's devices, one module per family. Each family's directory holds its code (the
//! parts on pins and the wiring) and its README; some directories here only document a board.
use board_kit::Device;

pub mod respeaker_lite;
pub mod respeaker_xvf3800;
pub mod reterminal_sticky;
pub mod sensecap_watcher;
pub mod xiao_esp32s3_sense;

/// Every Seeed Studio device the emulator knows.
pub fn devices() -> Vec<Device> {
    let mut v = Vec::new();
    v.extend(xiao_esp32s3_sense::devices());
    v.extend(respeaker_lite::devices());
    v.extend(reterminal_sticky::devices());
    v.extend(sensecap_watcher::devices());
    v.extend(respeaker_xvf3800::devices());
    v
}
