//! The machine around a chip, written once: the `Soc` implementations (ESP32-S3, ESP32-C3,
//! ESP32-C6) plug their cores, memory map, peripherals and interrupt controller into
//! `Machine<S>`, which owns the scheduler, device time, console, action scripts, the web UI
//! protocol, real-time pacing, the image loaders and the board interface (`board`); the
//! boards themselves and the chips on them are `board_kit` and `chips`.
// m5emu: the rewritten web layer leaves some upstream bookkeeping fields unused
#![allow(dead_code)]
pub mod ble;
pub mod audio;
pub mod board;
pub mod coproc;
pub mod cpu_clock;
mod console;
pub mod debug;
pub mod devtime;
pub mod elf;
pub mod gpio;
pub mod host;
pub mod hostport;
pub mod image;
pub mod json;
pub mod knobs;
pub mod load;
pub mod machine;
pub mod observe;
pub mod observers;
pub mod picture;
pub mod pinaudio;
pub mod pins;
pub mod png;
pub mod protocol;
pub mod rx_ctrl;
pub mod rx_ring;
pub mod semihost;
pub mod soc;
pub mod straps;
pub mod uart;
pub mod usb_host;
pub mod web;

/// The world around the chip (`crates/world`): the air, the network behind the access point.
pub use world;
pub use board::{Board, BoardModel, NoBoard, SpiTransfer};
pub use debug::DebugFlags;
pub use load::LoadKind;
pub use machine::{Console, Debug, Host, HostRequest, Machine, Realtime, Script, ScriptAction};
pub use observe::{Ctx, Observer, Wants};
pub use soc::{CoreState, GpioState, RunUntil, Soc, SocBus, Stop};
