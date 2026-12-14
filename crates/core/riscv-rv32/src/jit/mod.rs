//! Native code for blocks (`block.rs`). The x86-64 backend (`x64.rs`, Linux) compiles a block
//! to code that does what the block interpreter does, instruction for instruction, and calls
//! back into `exec_insn` for whatever it does not emit; elsewhere there is no backend and blocks
//! are interpreted.
#![allow(clippy::too_many_arguments)]

#[cfg(all(target_arch = "x86_64", target_os = "linux"))]
#[path = "x64.rs"]
mod native;

#[cfg(not(all(target_arch = "x86_64", target_os = "linux")))]
mod native {
    use crate::block::BlockInsn;
    use crate::bus::{Bus, FastMem};
    use crate::state::Cpu;
    pub const AVAILABLE: bool = false;
    pub const MAX_BLOCK_CODE: usize = 0;
    pub const CHAIN_ENTRY: usize = 0;
    pub struct CodeCache;
    impl CodeCache {
        pub fn new(_: usize) -> Option<CodeCache> { None }
        pub fn entry_point(&self, _: u32) -> *const u8 { std::ptr::null() }
        pub fn remaining(&self) -> usize { 0 }
        pub fn used(&self) -> usize { 0 }
        pub fn reset(&mut self) {}
    }
    pub struct Helpers;
    impl Helpers { pub fn shared<B: Bus>() -> &'static Helpers { &Helpers } }
    pub struct Link { pub ei: u32, pub start: u32, pub vidx: [u32; 2], pub ver: [u32; 2] }
    pub struct ChainCtx { pub entries: *const u8, pub code: *const u8, pub ok: u32 }
    pub fn compile(_: &mut CodeCache, _: &mut [BlockInsn], _: u32, _: bool, _: Link) -> Option<u32> { None }
    /// There is no code to run without a backend.
    ///
    /// # Safety
    /// Never called: `compile` produces no code.
    pub unsafe fn run<B: Bus>(_: *const u8, _: &mut Cpu, _: &mut B, _: &Helpers, _: u32, _: u32, _: Option<FastMem>, _: &ChainCtx) -> u32 { unreachable!() }
}

pub use native::*;
