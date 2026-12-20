//! Cyber VoCat's hook: the v2.0's power key, which drives its line both ways (high while
//! released, low while pressed), not a key that only pulls its pin to ground (logic the wiring
//! data cannot say). The rest of the board is the wiring in `device.toml`.
use board_kit::data::{Hook, HookDef};
use chips::power::Out;

/// The key's line: `level`, high while released, low while pressed.
#[derive(Default, emu_snap::Snap)]
pub struct PowerKey { down: bool }

impl Hook for PowerKey {
    fn out(&self, name: &str) -> Option<Out> { (name == "level").then_some(Out::Level(Some(!self.down))) }
    fn outs(&self) -> &'static [&'static str] { &["level"] }
    fn key(&mut self, id: &str, down: bool) -> bool {
        if id != "power" { return false; }
        self.down = down;
        true
    }
}

/// The hooks the family's data names.
pub const HOOKS: &[HookDef] = &[("power_key", || Box::new(PowerKey::default()))];
