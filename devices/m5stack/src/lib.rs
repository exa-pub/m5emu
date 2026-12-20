//! M5Stack's devices, one module per family. Each family's directory holds its code (the parts
//! on pins and the wiring) and its README.
use board_kit::Device;

pub mod cardputer;

/// Every M5Stack device the emulator knows.
pub fn devices() -> Vec<Device> {
    let mut v = Vec::new();
    v.extend(board_kit::data_family!("core2"));
    v.extend(board_kit::data_family!("cores3"));
    v.extend(board_kit::data_family!("basic"));
    v.extend(board_kit::data_family!("stickc"));
    v.extend(board_kit::data_family!("atoms3_echo_base"));
    v.extend(board_kit::data_family!("atom_echos3r"));
    v.extend(board_kit::data_family!("cardputer", cardputer::HOOKS));
    v.extend(board_kit::data_family!("sticks3"));
    v.extend(board_kit::data_family!("atom_echo"));
    v.extend(board_kit::data_family!("atoms3r_echo_base"));
    v.extend(board_kit::data_family!("atoms3"));
    v.extend(board_kit::data_family!("stickc_plus2"));
    v.extend(board_kit::data_family!("dial"));
    v.extend(board_kit::data_family!("stamps3"));
    v.extend(board_kit::data_family!("core_ink"));
    v.extend(board_kit::data_family!("paper"));
    v.extend(board_kit::data_family!("corep4x"));
    v.extend(board_kit::data_family!("tab5"));
    v.extend(board_kit::data_family!("atoms3r_cam_m12_echo_base"));
    v.extend(board_kit::data_family!("atommatrix_echo_base"));
    v.extend(board_kit::data_family!("stopwatch"));
    v.extend(board_kit::data_family!("atoms3r_echo_pyramid"));
    v.extend(board_kit::data_family!("stackchan"));
    v.extend(board_kit::data_family!("chain_captain"));
    v
}
