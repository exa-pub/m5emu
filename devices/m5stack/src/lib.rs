//! M5Stack's devices, one module per family. Each family's directory holds its code (the parts
//! on pins and the wiring) and its README.
use board_kit::Device;

pub mod atom_echo;
pub mod atom_echos3r;
pub mod atommatrix_echo_base;
pub mod atoms3;
pub mod atoms3_echo_base;
pub mod atoms3r_cam_m12_echo_base;
pub mod atoms3r_echo_base;
pub mod atoms3r_echo_pyramid;
pub mod basic;
pub mod cardputer;
pub mod chain_captain;
pub mod core2;
pub mod core_ink;
pub mod dial;
pub mod paper;
pub mod corep4x;
pub mod tab5;
pub mod cores3;
pub mod stackchan;
pub mod stamps3;
pub mod stickc;
pub mod stickc_plus2;
pub mod sticks3;
pub mod stopwatch;

/// Every M5Stack device the emulator knows.
pub fn devices() -> Vec<Device> {
    let mut v = Vec::new();
    v.extend(core2::devices());
    v.extend(cores3::devices());
    v.extend(basic::devices());
    v.extend(stickc::devices());
    v.extend(atoms3_echo_base::devices());
    v.extend(atom_echos3r::devices());
    v.extend(cardputer::devices());
    v.extend(sticks3::devices());
    v.extend(atom_echo::devices());
    v.extend(atoms3r_echo_base::devices());
    v.extend(atoms3::devices());
    v.extend(stickc_plus2::devices());
    v.extend(dial::devices());
    v.extend(stamps3::devices());
    v.extend(core_ink::devices());
    v.extend(paper::devices());
    v.extend(corep4x::devices());
    v.extend(tab5::devices());
    v.extend(atoms3r_cam_m12_echo_base::devices());
    v.extend(atommatrix_echo_base::devices());
    v.extend(stopwatch::devices());
    v.extend(atoms3r_echo_pyramid::devices());
    v.extend(stackchan::devices());
    v.extend(chain_captain::devices());
    v
}
