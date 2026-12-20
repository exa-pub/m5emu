//! LCKFB's devices, one module per family. Each family's directory holds its code (the parts
//! on pins and the wiring) and its README; some directories here only document a board.
use board_kit::Device;

pub mod szpi_esp32_c3;

/// Every LCKFB device the emulator knows.
pub fn devices() -> Vec<Device> {
    let mut v = Vec::new();
    v.extend(board_kit::data_family!("szpi_esp32_s3"));
    v.extend(szpi_esp32_c3::devices());
    v
}
