//! The contract between a CPU core and the SoC around it, shared by every core crate:
//! `Bus` (memory + the hooks generated code needs), `Core` (what a machine drives), `Trap`
//! (why a step stopped), `ClockTree` (derived peripheral clocks), and the AArch64 and x86-64
//! encoders any JIT can emit through. No dependencies, no chip knowledge.
pub mod blocks;
pub mod bus;
pub mod clock;
pub mod core;
pub mod pagemap;
pub mod softfp;
/// Espressif's QEMU as a differential oracle for the CPU crates' ignored tests.
#[cfg(feature = "oracle")]
pub mod oracle;
#[cfg(feature = "profile")]
pub mod prof;
/// Marks the rest of the enclosing scope as a phase of `prof` when the calling crate's
/// `profile` feature is on; nothing otherwise.
#[macro_export]
macro_rules! prof { ($p:ident) => { #[cfg(feature = "profile")] let _prof = $crate::prof::Ph::new($crate::prof::$p); } }
#[cfg(all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux")))]
pub mod jit_a64;
#[cfg(all(target_arch = "x86_64", target_os = "linux"))]
pub mod jit_x64;

pub use bus::{Bus, Fault, FlatRam};
pub use clock::{ClockDomain, ClockTree, Dividers};
pub use core::{
    CacheOperation, ControlEvent, ControlEventKind, Core, CostModel, ExecutionFacts,
    LifecycleFacts, LifecycleKind, MemoryAccess, MemoryAccessKind, StepKind, StepOutcome,
    TlbOperation, Trap,
};
