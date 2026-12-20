//! Espressif's devices, one module per family. Each family's directory holds its code (the parts
//! on pins and the wiring) and its README; most directories here only document a board.
use board_kit::Device;

pub mod esp32_p4_function_ev_board;
pub mod esp32_s31_function_coreboard_1;
pub mod esp32_s31_korvo_1;
pub mod esp32_s3_box;
pub mod esp32_s3_box_3;
pub mod esp32_s3_box_lite;
pub mod esp32_s3_eye;
pub mod esp32_korvo;
pub mod esp32_s3_korvo_1;
pub mod esp32_s3_korvo_2;
pub mod esp32_s3_lcd_ev_board;
pub mod esp32_s3_usb_otg;
pub mod esp_hi;
pub mod esp_mosaico;
pub mod esp_sensairshuttle;
pub mod esp_spot;
pub mod esp_vocat;
pub mod sparkbot;

/// Every Espressif device the emulator knows.
pub fn devices() -> Vec<Device> {
    let mut v = Vec::new();
    v.extend(esp32_s3_box_3::devices());
    v.extend(esp32_s3_box::devices());
    v.extend(esp32_s3_box_lite::devices());
    v.extend(esp32_s3_eye::devices());
    v.extend(esp32_s3_korvo_2::devices());
    v.extend(esp32_s3_lcd_ev_board::devices());
    v.extend(esp32_s3_usb_otg::devices());
    v.extend(sparkbot::devices());
    v.extend(esp_spot::devices());
    v.extend(esp32_s3_korvo_1::devices());
    v.extend(esp32_korvo::devices());
    v.extend(esp_hi::devices());
    v.extend(esp_sensairshuttle::devices());
    v.extend(esp_vocat::devices());
    v.extend(esp32_p4_function_ev_board::devices());
    v.extend(esp32_s31_function_coreboard_1::devices());
    v.extend(esp32_s31_korvo_1::devices());
    v.extend(esp_mosaico::devices());
    v
}
