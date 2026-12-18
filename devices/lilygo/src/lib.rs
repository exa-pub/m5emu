//! LilyGO's devices, one module per family. Each family's directory holds its code (the parts
//! on pins and the wiring) and its README; most directories here only document a board.
use board_kit::Device;

pub mod t_cameraplus_s3;
pub mod t_circle_s3;
pub mod t_deck;
pub mod t_display_p4;
pub mod t_display_s3;
pub mod t_display_s3_amoled;
pub mod t_display_s3_pro_mvsr_lora;

/// Every LilyGO device the emulator knows.
pub fn devices() -> Vec<Device> {
    let mut v = Vec::new();
    v.extend(t_cameraplus_s3::devices());
    v.extend(t_circle_s3::devices());
    v.extend(t_deck::devices());
    v.extend(t_display_p4::devices());
    v.extend(t_display_s3::devices());
    v.extend(t_display_s3_amoled::devices());
    v.extend(t_display_s3_pro_mvsr_lora::devices());
    v
}
