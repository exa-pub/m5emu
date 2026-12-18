//! Alientek's devices, one module per family. Each family's directory holds its code (the parts
//! on pins and the wiring) and its README; some directories here only document a board.
use board_kit::Device;

pub mod atk_dnesp32s3;
pub mod atk_dnesp32s3_box;
pub mod atk_dnesp32s3_box0;
pub mod atk_dnesp32s3_box2;
pub mod atk_dnesp32s3_box3;
pub mod atk_dnesp32s3m;

/// Every Alientek device the emulator knows.
pub fn devices() -> Vec<Device> {
    let mut v = Vec::new();
    v.extend(atk_dnesp32s3_box::devices());
    v.extend(atk_dnesp32s3_box0::devices());
    v.extend(atk_dnesp32s3_box2::devices());
    v.extend(atk_dnesp32s3_box3::devices());
    v.extend(atk_dnesp32s3::devices());
    v.extend(atk_dnesp32s3m::devices());
    v
}
