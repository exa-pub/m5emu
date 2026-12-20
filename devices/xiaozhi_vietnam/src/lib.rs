//! Boards of the Vietnamese xiaozhi fork ("Xiaozhi AI-IoT Vietnam"), one module per family. Each
//! family's directory holds its code (the parts on pins and the wiring) and its README.
use board_kit::Device;

pub mod dtd;
pub mod nvt;
pub mod s3_lcd_2_4_ml307;

/// Every device of the Vietnamese fork the emulator knows.
pub fn devices() -> Vec<Device> {
    let mut v = Vec::new();
    v.extend(dtd::devices());
    v.extend(nvt::devices());
    v.extend(s3_lcd_2_4_ml307::devices());
    v
}
