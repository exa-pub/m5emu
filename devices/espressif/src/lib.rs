//! Espressif's devices, one module per family. Each family's directory holds its code (the parts
//! on pins and the wiring) and its README; most directories here only document a board.
use board_kit::Device;

pub mod esp32_p4_function_ev_board;
pub mod esp32_s31_function_coreboard_1;
pub mod esp32_s31_korvo_1;
pub mod esp32_s3_box_3;
pub mod esp32_s3_box_lite;
<<<<<<< HEAD
pub mod esp32_s3_korvo_2;
=======
pub mod esp32_s3_eye;
pub mod esp32_korvo;
pub mod esp32_s3_korvo_1;
>>>>>>> dev/board-data
pub mod esp32_s3_lcd_ev_board;
pub mod esp_vocat;

/// Every Espressif device the emulator knows.
pub fn devices() -> Vec<Device> {
    let mut v = Vec::new();
    v.extend(board_kit::data_family!("esp32_s3_box_3", esp32_s3_box_3::HOOKS));
    v.extend(board_kit::data_family!("esp32_s3_box", esp32_s3_box_3::HOOKS));
    v.extend(esp32_s3_box_lite::devices());
<<<<<<< HEAD
    v.extend(board_kit::data_family!("esp32_s3_eye"));
    v.extend(esp32_s3_korvo_2::devices());
=======
    v.extend(esp32_s3_eye::devices());
    v.extend(board_kit::data_family!("esp32_s3_korvo_2"));
>>>>>>> dev/board-data
    v.extend(esp32_s3_lcd_ev_board::devices());
    v.extend(board_kit::data_family!("esp32_s3_usb_otg"));
    v.extend(board_kit::data_family!("sparkbot"));
    v.extend(board_kit::data_family!("esp_spot"));
    v.extend(board_kit::data_family!("esp32_s3_korvo_1"));
    v.extend(board_kit::data_family!("esp32_korvo"));
    v.extend(board_kit::data_family!("esp_hi"));
    v.extend(board_kit::data_family!("esp_sensairshuttle"));
    v.extend(esp_vocat::devices());
    v.extend(esp32_p4_function_ev_board::devices());
    v.extend(esp32_s31_function_coreboard_1::devices());
    v.extend(esp32_s31_korvo_1::devices());
    v.extend(board_kit::data_family!("esp_mosaico"));
    v
}
