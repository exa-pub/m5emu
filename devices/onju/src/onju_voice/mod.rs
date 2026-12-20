//! Onju Voice's hook: the Nest Mini's mute slide switch, which the page's `mute` key moves (a
//! position held between presses is logic the wiring data cannot say). The rest of the board is
//! the wiring in `device.toml`.
use board_kit::data::{Hook, HookDef};
use chips::power::Out;

/// The slide switch: in the microphone-on position it pulls GPIO 38 low, in the muted one it
/// lets the pin rise (guess, README: what the ESPHome configuration's reading of it implies).
/// It starts unmuted; each press of its key moves it.
#[derive(Default, emu_snap::Snap)]
pub struct MuteSwitch { muted: bool }

impl Hook for MuteSwitch {
    /// `level`: low while unmuted, released while muted.
    fn out(&self, name: &str) -> Option<Out> { (name == "level").then_some(Out::Level(if self.muted { None } else { Some(false) })) }
    fn outs(&self) -> &'static [&'static str] { &["level"] }
    fn key(&mut self, id: &str, down: bool) -> bool {
        if id != "mute" { return false; }
        if down { self.muted = !self.muted; }
        true
    }
}

/// The hooks the family's data names.
pub const HOOKS: &[HookDef] = &[("mute_switch", || Box::new(MuteSwitch::default()))];
