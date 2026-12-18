//! Boards sold without a maker's name, one module per family. Each family's directory holds its
//! code (the parts on pins and the wiring) and its README; some directories here only document a
//! board.
use board_kit::Device;

pub mod aicoders3;
pub mod minispeaker_0_96;
pub mod surfer_c3_1_14_tft;
pub mod hu_087;
pub mod lc_s3_wifi_1_54_tft;

/// Every unbranded device the emulator knows.
pub fn devices() -> Vec<Device> {
    let mut v = Vec::new();
    v.extend(lc_s3_wifi_1_54_tft::devices());
    v.extend(hu_087::devices());
    v.extend(surfer_c3_1_14_tft::devices());
    v.extend(aicoders3::devices());
    v.extend(minispeaker_0_96::devices());
    v
}
