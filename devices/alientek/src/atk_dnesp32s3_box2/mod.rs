//! The ATK-DNESP32S3-BOX2's keys Q and M, a hook of its wiring (`device.toml`): they pull the
//! XL9555's P0.6 and P0.7 high while pressed (the expander's other keys pull low), so the wiring
//! puts their levels on those inputs (`keys.q`, `keys.m`).
use board_kit::data::{Hook, HookDef};
use chips::power::Out;

#[derive(Default, emu_snap::Snap)]
pub struct HighKeys { q: bool, m: bool }
impl Hook for HighKeys {
    fn out(&self, name: &str) -> Option<Out> {
        match name { "q" => Some(Out::Level(Some(self.q))), "m" => Some(Out::Level(Some(self.m))), _ => None }
    }
    fn outs(&self) -> &'static [&'static str] { &["q", "m"] }
    fn key(&mut self, id: &str, down: bool) -> bool {
        match id { "q" => self.q = down, "m" => self.m = down, _ => return false }
        true
    }
}

/// The hooks the BOX2's data names.
pub const HOOKS: &[HookDef] = &[("high_keys", || Box::new(HighKeys::default()))];
