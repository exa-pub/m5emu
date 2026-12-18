//! What a block cache is made of, whatever the ISA: the entry table that maps a pc to a decoded
//! block and its compiled code, the check that the block is still what memory holds, and the
//! contract between the cache and generated code.
//!
//! A block is a straight run of decoded instructions in an arena owned by the core. Its entry
//! remembers the pages (`Bus::code_page`) of its first and last byte and their versions when it
//! was decoded (`Bus::page_versions`): the block is valid while both still match. Generated code
//! that goes on into the next block without returning (block linking) finds that block's entry
//! itself, through `layout`, and checks its versions in the block's chain entry.
//!
//! The cycle contract. Compiled code and the block interpreter retire instructions exactly as
//! the core's single-step interpreter does: the same instructions, in the same dispatches, with
//! the same counters at every point the guest or the machine can look. Code returns
//! `done | exit << 16`, where `done` counts every instruction it started, including one that
//! trapped (`EXIT_TRAP`); `EXIT_TRAP_PRE` is a trap taken before an instruction (an Xtensa window
//! overflow), which a loop over `step` counts as one more iteration. The core adds `done` to its
//! counters after the call, so an instruction whose helper reads them must start its block and
//! must not be reached by linking (`Entry::chain` false).

/// An entry. `code` is the compiled code's offset in the code cache (`NONE` without).
/// `chain`: generated code may enter this block from another one. `aux` is the core's own.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, emu_snap::Snap)]
pub struct Entry { pub pc: u32, pub start: u32, pub n: u16, pub chain: bool, pub aux: u8, pub vidx: [u32; 2], pub ver: [u32; 2], pub code: u32 }
const _: () = assert!(std::mem::size_of::<Entry>() == 32);

/// No compiled code.
pub const NONE: u32 = u32::MAX;

impl Entry {
    /// pc 1 is never a block start on either ISA: the empty slot.
    pub const EMPTY: Entry = Entry { pc: 1, start: 0, n: 0, chain: false, aux: 0, vidx: [0; 2], ver: [0; 2], code: NONE };
    /// The bytes it was decoded from are still in memory.
    #[inline(always)]
    pub fn valid(&self, pv: &[u32]) -> bool {
        pv.get(self.vidx[0] as usize).copied().unwrap_or(0) == self.ver[0] && pv.get(self.vidx[1] as usize).copied().unwrap_or(0) == self.ver[1]
    }
}

/// The slot of `pc` in a table of `mask + 1` entries. Generated code computes the same.
#[inline(always)]
pub fn index(pc: u32, mask: usize) -> usize { ((pc >> 1) ^ (pc >> 16)) as usize & mask }

/// The multiplier of `index_mul` (Fibonacci hashing: 2^32 / the golden ratio).
pub const MUL: u32 = 0x9e37_79b1;
/// The slot of `pc` in a table of `1 << bits` entries, for code spread over regions whose
/// addresses differ only in high bits (ROM, SRAM and flash on RISC-V), which `index` folds onto
/// each other.
#[inline(always)]
pub fn index_mul(pc: u32, bits: u32) -> usize { ((pc >> 1).wrapping_mul(MUL) >> (32 - bits)) as usize }

/// How generated code finds a pc's slot: `index` with this mask, or `index_mul` with these bits.
#[derive(Clone, Copy, Debug, emu_snap::Snap)]
pub enum Hash { Xor(u32), Mul(u32) }

/// Where generated code finds an entry's fields.
pub mod layout {
    use super::Entry;
    pub const PC: i32 = std::mem::offset_of!(Entry, pc) as i32;
    pub const CHAIN: i32 = std::mem::offset_of!(Entry, chain) as i32;
    pub const CODE: i32 = std::mem::offset_of!(Entry, code) as i32;
    pub const START: i32 = std::mem::offset_of!(Entry, start) as i32;
    /// log2 of the entry size
    pub const SHIFT: u8 = std::mem::size_of::<Entry>().trailing_zeros() as u8;
    const _: () = assert!(std::mem::size_of::<Entry>().is_power_of_two());
}

/// `M5EMU_JIT_FLUSH_EVERY`: flush a block cache every this many builds (0, the default: only
/// when it is full). Writing the code cache over and over makes stale-code bugs show at once.
pub fn flush_every_from_env() -> u64 {
    static N: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    *N.get_or_init(|| std::env::var("M5EMU_JIT_FLUSH_EVERY").ok().and_then(|v| v.parse().ok()).unwrap_or(0))
}

/// Exit codes of compiled code (bits 16.. of its result).
pub const EXIT_END: u32 = 0;
pub const EXIT_LEFT: u32 = 1;
pub const EXIT_TRAP: u32 = 2;
pub const EXIT_CUT: u32 = 3;
pub const EXIT_TRAP_PRE: u32 = 4;
