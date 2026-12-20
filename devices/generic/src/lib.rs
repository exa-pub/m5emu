//! Boards sold without a maker's name, one directory per family: its `device.toml` (the parts
//! on pins and the wiring, built by `board_kit::data_family!`) and its README; some directories
//! here only document a board.
use board_kit::Device;

/// Every unbranded device the emulator knows.
pub fn devices() -> Vec<Device> {
    let mut v = Vec::new();
    v.extend(board_kit::data_family!("lc_s3_wifi_1_54_tft"));
    v.extend(board_kit::data_family!("hu_087"));
    v.extend(board_kit::data_family!("surfer_c3_1_14_tft"));
    v.extend(board_kit::data_family!("aicoders3"));
    v.extend(board_kit::data_family!("minispeaker_0_96"));
    v
}
