//! The ReSpeaker Lite's microphone mute, a hook of its wiring (`device.toml`): the XMOS toggles
//! its mute on each press of the Mute button and on each low pulse the ESP32-S3 gives on GPIO4
//! (formatBCE's `mute_toggle`; input `pulse`, asserted while GPIO4 is driven low). Its output
//! `muted` starts unmuted. Which edge of the pulse the XMOS takes is a guess (the falling one).
use board_kit::data::{Hook, HookDef};
use chips::power::Out;
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Default, emu_snap::Snap)]
pub struct MuteToggle { muted: AtomicBool, pulse: AtomicBool }
impl MuteToggle {
    fn toggle(&self) { self.muted.fetch_xor(true, Ordering::Relaxed); }
}
impl Hook for MuteToggle {
    fn out(&self, name: &str) -> Option<Out> { (name == "muted").then(|| Out::Level(Some(self.muted.load(Ordering::Relaxed)))) }
    fn outs(&self) -> &'static [&'static str] { &["muted"] }
    fn ins(&self) -> &'static [&'static str] { &["pulse"] }
    /// The falling edge of GPIO4 toggles the mute.
    fn input(&self, _: &str, low: bool) {
        if low && !self.pulse.swap(true, Ordering::Relaxed) { self.toggle(); }
        if !low { self.pulse.store(false, Ordering::Relaxed); }
    }
    /// The Mute button goes to the XMOS, which toggles its mute.
    fn key(&mut self, _: &str, down: bool) -> bool {
        if down { self.toggle(); }
        true
    }
}

/// The hooks the ReSpeaker Lite's data names.
pub const HOOKS: &[HookDef] = &[("mute_toggle", || Box::new(MuteToggle::default()))];
