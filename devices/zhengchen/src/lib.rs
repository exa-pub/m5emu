//! Zhengchen's devices, one module per family. Each family's directory holds its code (the parts on
//! pins and the wiring) and its README; some directories here only document a board.
use board_kit::Device;

pub mod ai_camera;
pub mod tft_1_54;

/// Every Zhengchen device the emulator knows.
pub fn devices() -> Vec<Device> {
    let mut v = Vec::new();
    v.extend(ai_camera::devices());
    v.extend(tft_1_54::devices());
    v
}
