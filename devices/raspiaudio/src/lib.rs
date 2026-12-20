//! RaspiAudio's devices, one module per family. Each family's directory holds its code (the parts
//! on pins and the wiring) and its README; some directories here only document a board.
use board_kit::Device;

/// Every RaspiAudio device the emulator knows.
pub fn devices() -> Vec<Device> {
    let mut v = Vec::new();
    v.extend(board_kit::data_family!("mangacast"));
    v.extend(board_kit::data_family!("muse_luxe"));
    v.extend(board_kit::data_family!("muse_proto"));
    v.extend(board_kit::data_family!("muse_radio"));
    v
}
