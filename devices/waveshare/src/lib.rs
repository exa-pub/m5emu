//! Waveshare's devices, one module per family. Each family's directory holds its code (the parts
//! on pins and the wiring) and its README; most directories here only document a board.
use board_kit::Device;

pub mod esp32_c5_touch_lcd_1_69;
pub mod esp32_c5_touch_lcd_2_8;
pub mod esp32_c5_touch_lcd_3_5;
pub mod esp32_c6_epaper_1_54;
pub mod esp32_c6_lcd_0_85;
pub mod esp32_c6_lcd_1_69;
pub mod esp32_c6_touch_amoled_1_32;
pub mod esp32_c6_touch_amoled_1_43;
pub mod esp32_c6_touch_amoled_1_8;
pub mod esp32_c6_touch_amoled_2_06;
pub mod esp32_c6_touch_amoled_2_16;
pub mod esp32_c6_touch_lcd_1_54;
pub mod esp32_c6_touch_lcd_1_83;
pub mod esp32_c6_touch_lcd_2_8;
pub mod esp32_p4_86_panel;
pub mod esp32_p4_nano;
pub mod esp32_p4_wifi6_touch_lcd;
pub mod esp32_p4_wifi6_touch_lcd_3_5;
pub mod esp32_s3_audio_board;
pub mod esp32_s3_cam;
pub mod esp32_s3_epaper_1_54;
pub mod esp32_s3_epaper_3_97;
pub mod esp32_s3_lcd_0_85;
pub mod esp32_s3_rlcd_4_2;
pub mod esp32_s3_touch_amoled_1_32;
pub mod esp32_s3_touch_amoled_1_43c;
pub mod esp32_s3_touch_amoled_1_75;
pub mod esp32_s3_touch_amoled_1_8;
pub mod esp32_s3_touch_amoled_2_06;
pub mod esp32_s3_touch_amoled_2_16;
pub mod esp32_s3_touch_lcd_1_46;
pub mod esp32_s3_touch_lcd_1_54;
pub mod esp32_s3_touch_lcd_1_83;
pub mod esp32_s3_touch_lcd_1_85;
pub mod esp32_s3_touch_lcd_3_49;
pub mod esp32_s3_touch_lcd_3_5;
pub mod esp32_s3_touch_lcd_4_3c;
pub mod esp32_s3_touch_lcd_4b;
pub mod esp32_touch_lcd_3_5;

/// Every Waveshare device the emulator knows.
pub fn devices() -> Vec<Device> {
    let mut v = Vec::new();
    v.extend(esp32_c5_touch_lcd_1_69::devices());
    v.extend(esp32_c5_touch_lcd_2_8::devices());
    v.extend(esp32_c5_touch_lcd_3_5::devices());
    v.extend(esp32_c6_epaper_1_54::devices());
    v.extend(esp32_c6_lcd_0_85::devices());
    v.extend(esp32_c6_lcd_1_69::devices());
    v.extend(esp32_c6_touch_amoled_1_32::devices());
    v.extend(esp32_c6_touch_amoled_1_43::devices());
    v.extend(esp32_c6_touch_amoled_1_8::devices());
    v.extend(esp32_c6_touch_amoled_2_06::devices());
    v.extend(esp32_c6_touch_amoled_2_16::devices());
    v.extend(esp32_c6_touch_lcd_1_54::devices());
    v.extend(esp32_c6_touch_lcd_1_83::devices());
    v.extend(esp32_c6_touch_lcd_2_8::devices());
    v.extend(esp32_p4_86_panel::devices());
    v.extend(esp32_p4_nano::devices());
    v.extend(esp32_p4_wifi6_touch_lcd::devices());
    v.extend(esp32_p4_wifi6_touch_lcd_3_5::devices());
    v.extend(esp32_s3_audio_board::devices());
    v.extend(esp32_s3_cam::devices());
    v.extend(esp32_s3_epaper_1_54::devices());
    v.extend(esp32_s3_epaper_3_97::devices());
    v.extend(esp32_s3_lcd_0_85::devices());
    v.extend(esp32_s3_rlcd_4_2::devices());
    v.extend(esp32_s3_touch_amoled_1_32::devices());
    v.extend(esp32_s3_touch_amoled_1_43c::devices());
    v.extend(esp32_s3_touch_amoled_1_75::devices());
    v.extend(esp32_s3_touch_amoled_2_06::devices());
    v.extend(esp32_s3_touch_amoled_2_16::devices());
    v.extend(esp32_s3_touch_amoled_1_8::devices());
    v.extend(esp32_s3_touch_lcd_1_46::devices());
    v.extend(esp32_s3_touch_lcd_1_54::devices());
    v.extend(esp32_s3_touch_lcd_1_83::devices());
    v.extend(esp32_s3_touch_lcd_1_85::devices());
    v.extend(esp32_s3_touch_lcd_3_49::devices());
    v.extend(esp32_s3_touch_lcd_3_5::devices());
    v.extend(esp32_s3_touch_lcd_4_3c::devices());
    v.extend(esp32_s3_touch_lcd_4b::devices());
    v.extend(esp32_touch_lcd_3_5::devices());
    v
}
