//! Espressif's devices, one module per family. Most directories here only document a board.
use board_kit::Device;

pub mod esp32_p4_function_ev_board;

/// Every Espressif device the emulator knows.
pub fn devices() -> Vec<Device> {
    let mut v = Vec::new();
    v.extend(esp32_p4_function_ev_board::devices());
    v
}
