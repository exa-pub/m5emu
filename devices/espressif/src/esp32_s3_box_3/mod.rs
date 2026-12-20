//! The mute flip-flop of the ESP32-S3-BOX-3 and the first ESP32-S3-BOX, a hook of their wiring
//! (`device.toml`): the mute key goes through a buffer into a D flip-flop (SN74LVC2G74,
//! SCH_ESP32-S3-BOX-3-MB_V1.1 sheet 1) that toggles on each press. Its outputs: `muted`
//! (MUTE_PWR, which cuts the ES7210's supply) and `status_l` (MUTE_STATUS_L, low while muted,
//! to GPIO1). It starts unmuted at power-on (a guess, in the README).
use board_kit::data::{Hook, HookDef};
use chips::power::Out;

#[derive(Default, emu_snap::Snap)]
pub struct MuteFlipFlop { muted: bool }
impl Hook for MuteFlipFlop {
    fn out(&self, name: &str) -> Option<Out> {
        match name { "muted" => Some(Out::Level(Some(self.muted))), "status_l" => Some(Out::Level(Some(!self.muted))), _ => None }
    }
    fn outs(&self) -> &'static [&'static str] { &["muted", "status_l"] }
    /// The mute key clocks the flip-flop: each press toggles it.
    fn key(&mut self, _: &str, down: bool) -> bool {
        if down { self.muted = !self.muted; }
        true
    }
}

/// The hooks the BOXes' data names.
pub const HOOKS: &[HookDef] = &[("mute", || Box::new(MuteFlipFlop::default()))];
