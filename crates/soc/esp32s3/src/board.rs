//! The board interface the SoC drives (`esp_soc::board`). A SoC models no board: the machine
//! starts with `NoBoard` (nothing on the pins), and the emulator puts the device's
//! `board_kit::Board` in its place (`crates/m5emu/src/chip.rs`).
pub use esp_soc::board::{Board, BoardEdge, BoardModel, NoBoard, VirtualCycle};
