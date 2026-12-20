//! Waveshare's devices, one module per family. Each family's directory holds its code (the parts
//! on pins and the wiring) and its README; most directories here only document a board.
use board_kit::Device;

pub mod esp32_p4_86_panel;
pub mod esp32_p4_nano;
pub mod esp32_p4_wifi6_touch_lcd;
pub mod esp32_p4_wifi6_touch_lcd_3_5;
pub mod esp32_s3_rgb_matrix;
pub mod esp32_s3_touch_lcd_4_3c;
pub mod esp32_s3_touch_lcd_4b;
pub mod esp32_s3_touch_lcd_7c;

/// Every Waveshare device the emulator knows.
pub fn devices() -> Vec<Device> {
    let mut v = Vec::new();
    v.extend(board_kit::data_family!("esp32_c5_touch_lcd_1_69"));
    v.extend(board_kit::data_family!("esp32_c5_touch_lcd_2_8"));
    v.extend(board_kit::data_family!("esp32_c5_touch_lcd_3_5"));
    v.extend(board_kit::data_family!("esp32_c6_epaper_1_54"));
    v.extend(board_kit::data_family!("esp32_c6_lcd_0_85"));
    v.extend(board_kit::data_family!("esp32_c6_lcd_1_69"));
    v.extend(board_kit::data_family!("esp32_c6_touch_amoled_1_32"));
    v.extend(board_kit::data_family!("esp32_c6_touch_amoled_1_43"));
    v.extend(board_kit::data_family!("esp32_c6_touch_amoled_1_8"));
    v.extend(board_kit::data_family!("esp32_c6_touch_amoled_2_06"));
    v.extend(board_kit::data_family!("esp32_c6_touch_amoled_2_16"));
    v.extend(board_kit::data_family!("esp32_c6_touch_lcd_1_54"));
    v.extend(board_kit::data_family!("esp32_c6_touch_lcd_1_83"));
    v.extend(board_kit::data_family!("esp32_c6_touch_lcd_2_8"));
    v.extend(esp32_p4_86_panel::devices());
    v.extend(esp32_p4_nano::devices());
    v.extend(esp32_p4_wifi6_touch_lcd::devices());
    v.extend(esp32_p4_wifi6_touch_lcd_3_5::devices());
    v.extend(board_kit::data_family!("esp32_s3_audio_board"));
    v.extend(board_kit::data_family!("esp32_s3_cam"));
    v.extend(board_kit::data_family!("esp32_s3_epaper_1_54"));
    v.extend(board_kit::data_family!("esp32_s3_epaper_3_97"));
    v.extend(board_kit::data_family!("esp32_s3_lcd_0_85"));
    v.extend(esp32_s3_rgb_matrix::devices());
    v.extend(board_kit::data_family!("esp32_s3_rlcd_4_2"));
    v.extend(board_kit::data_family!("esp32_s3_touch_amoled_1_32"));
    v.extend(board_kit::data_family!("esp32_s3_touch_amoled_1_43c"));
    v.extend(board_kit::data_family!("esp32_s3_touch_amoled_1_75"));
    v.extend(board_kit::data_family!("esp32_s3_touch_amoled_2_06"));
    v.extend(board_kit::data_family!("esp32_s3_touch_amoled_2_16"));
    v.extend(board_kit::data_family!("esp32_s3_touch_amoled_1_8"));
    v.extend(board_kit::data_family!("esp32_s3_touch_lcd_1_46"));
    v.extend(board_kit::data_family!("esp32_s3_touch_lcd_1_54"));
    v.extend(board_kit::data_family!("esp32_s3_touch_lcd_1_83"));
    v.extend(board_kit::data_family!("esp32_s3_touch_lcd_1_85"));
    v.extend(board_kit::data_family!("esp32_s3_touch_lcd_3_49"));
    v.extend(board_kit::data_family!("esp32_s3_touch_lcd_3_5"));
    v.extend(esp32_s3_touch_lcd_4_3c::devices());
    v.extend(esp32_s3_touch_lcd_4b::devices());
    v.extend(esp32_s3_touch_lcd_7c::devices());
    v.extend(board_kit::data_family!("esp32_touch_lcd_3_5"));
    v
}
