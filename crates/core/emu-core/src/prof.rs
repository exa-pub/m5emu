//! A development profiler for the run loop (feature `profile`, `m5emu --profile-jit`). Each
//! section of the loop, the core and the bus marks itself in `PHASE` while it runs, and a
//! sampling thread counts which phase it finds. That attributes time exactly, also to generated
//! code, which sampling profilers cannot unwind out of. Marks are a load and a store; without
//! the feature they do not exist.
use std::sync::atomic::{AtomicU8, Ordering};

pub static PHASE: AtomicU8 = AtomicU8::new(0);

/// The phases and their names, indexed by phase number.
pub const MACHINE: u8 = 0;
pub const GENERATED: u8 = 1;
pub const H_EXEC: u8 = 2;
pub const H_READ: u8 = 3;
pub const H_WRITE: u8 = 4;
pub const H_OTHER: u8 = 5;
pub const FIND_BLOCK: u8 = 6;
pub const RUN_BLOCK: u8 = 7;
pub const AFTER_ROUND: u8 = 8;
pub const FINISH_STEP: u8 = 9;
pub const DEVICE_TIME: u8 = 10;
pub const DEVICE_SET: u8 = 11;
pub const DEVICE_AUDIO: u8 = 12;
pub const DEVICE_BOARD: u8 = 13;
pub const TICK_BUDGET: u8 = 14;
pub const NAMES: [&str; 15] = [
    "machine loop (rounds, dispatch)", "generated code", "interpreted instructions (h_exec)", "loads through the bus (h_read)",
    "stores through the bus (h_write)", "other helpers", "block lookup (find_block)", "rest of run_block",
    "device tick per round", "after a dispatch (interrupt refresh)", "device time on register access (rest)",
    "  device set tick", "  audio (I2S)", "  board, GPIO, RMT, WiFi", "  tick budget",
];

/// Marks a phase for as long as it lives, then restores the one it interrupted.
pub struct Ph(u8);
impl Ph {
    #[inline(always)]
    pub fn new(p: u8) -> Ph { let old = PHASE.load(Ordering::Relaxed); PHASE.store(p, Ordering::Relaxed); Ph(old) }
}
impl Drop for Ph {
    #[inline(always)]
    fn drop(&mut self) { PHASE.store(self.0, Ordering::Relaxed); }
}
