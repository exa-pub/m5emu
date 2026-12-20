//! Seeed Studio's devices, one module per family. Each family's directory holds its code (the
//! parts on pins and the wiring) and its README; some directories here only document a board.
use board_kit::Device;

pub mod respeaker_lite;

/// Every Seeed Studio device the emulator knows.
pub fn devices() -> Vec<Device> {
    let mut v = Vec::new();
    v.extend(board_kit::data_family!("xiao_esp32s3_sense"));
    v.extend(board_kit::data_family!("respeaker_lite", respeaker_lite::HOOKS));
    v.extend(board_kit::data_family!("reterminal_sticky"));
    v.extend(board_kit::data_family!("sensecap_watcher"));
    v.extend(board_kit::data_family!("respeaker_xvf3800"));
    v
}
