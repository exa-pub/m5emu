//! Alientek's devices, one module per family. Each family's directory holds its code (the parts
//! on pins and the wiring) and its README; some directories here only document a board.
use board_kit::Device;

pub mod atk_dnesp32s3_box2;
pub mod atk_dnesp32s3m;

/// Every Alientek device the emulator knows.
pub fn devices() -> Vec<Device> {
    let mut v = Vec::new();
    v.extend(board_kit::data_family!("atk_dnesp32s3_box"));
    v.extend(board_kit::data_family!("atk_dnesp32s3_box0"));
    v.extend(board_kit::data_family!("atk_dnesp32s3_box2", atk_dnesp32s3_box2::HOOKS));
    v.extend(board_kit::data_family!("atk_dnesp32s3_box3"));
    v.extend(board_kit::data_family!("atk_dnesp32s3"));
    v.extend(atk_dnesp32s3m::devices());
    v
}
