//! Boards of the Vietnamese xiaozhi fork ("Xiaozhi AI-IoT Vietnam"), one module per family. Each
//! family's directory holds its code (the parts on pins and the wiring) and its README.
use board_kit::Device;

/// Every device of the Vietnamese fork the emulator knows.
pub fn devices() -> Vec<Device> {
    let mut v = Vec::new();
    v.extend(board_kit::data_family!("dtd"));
    v.extend(board_kit::data_family!("nvt"));
    v.extend(board_kit::data_family!("s3_lcd_2_4_ml307"));
    v
}
