//! The board interface the SoC drives (`esp_soc::board`). A SoC models no board: the machine
//! starts with `NoBoard`, and the emulator puts the device's `board_kit::Board` in its place.
pub use esp_soc::{Board, BoardModel, NoBoard};
