//! The environment variables a run of the emulator reads, and what each may change. A run
//! repeats when its options, seed and epoch repeat; these are the only other inputs, so each
//! is named here with its effect, the front-end logs the ones that are set
//! (`[emu] environment: ...`), and a snapshot records them in its header so that a run with
//! other values refuses to load it. `crates/m5emu/tests/architecture.rs` fails when the source
//! reads a variable this list does not name. The table for people is in CONTRIBUTING.md.

/// What setting a variable does to a run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    /// changes what the firmware sees: its results are not those of a run without it
    Results,
    /// changes how the emulator computes, claimed to change no result (console, screen, the
    /// registers at the end); `scripts/regress.py --twice env:NAME=VALUE` checks the claim
    Exact,
    /// what the emulator prints or writes besides the run (logs, traces, dumps)
    Output,
}

pub struct Knob { pub name: &'static str, pub effect: Effect, pub what: &'static str }

/// Every variable the emulator itself reads at run time (tests and scripts have their own).
pub const KNOBS: &[Knob] = &[
    Knob { name: "ESP_EMU_FAKE_READ", effect: Effect::Results, what: "S3 only: ADDR:OR[:AND],... applied to register reads, an experiment hook" },
    Knob { name: "ESP32SIM_VQ_NATIVE", effect: Effect::Results, what: "S3 only: deferred device accesses on a native host; exact only with --no-jit" },
    Knob { name: "ESP32SIM_VQ", effect: Effect::Exact, what: "most quanta one core runs while the others idle (virtual quanta; 1 = off)" },
    Knob { name: "ESP32SIM_BB", effect: Effect::Exact, what: "most whole rounds batched while every core is busy (1 = off)" },
    Knob { name: "M5EMU_EAGER_DEVICES", effect: Effect::Exact, what: "deliver device time at every round instead of lazily" },
    Knob { name: "M5EMU_INTERPRET_BLOCKS", effect: Effect::Exact, what: "RISC-V: run decoded blocks without compiling them" },
    Knob { name: "M5EMU_JIT_FLUSH_EVERY", effect: Effect::Exact, what: "flush the block caches every N builds" },
    Knob { name: "ESP_EMU_DEBUG", effect: Effect::Output, what: "the areas that print what they do (--debug)" },
    Knob { name: "ESP_EMU_RT_LOG", effect: Effect::Output, what: "print the real-time pacing (--debug rt)" },
    Knob { name: "ESP_EMU_LOG_ALL", effect: Effect::Output, what: "print every register access (--debug mmio)" },
    Knob { name: "M5EMU_TRACE", effect: Effect::Output, what: "every instruction from the Nth on, to stderr" },
    Knob { name: "M5EMU_TRACE_FN", effect: Effect::Output, what: "every call of the named functions (needs --elf)" },
    Knob { name: "M5EMU_DUMP", effect: Effect::Output, what: "ADDR:LEN:FILE,...: memory into files when the run ends" },
    Knob { name: "M5EMU_SNAPSHOT_MAP", effect: Effect::Output, what: "beside a saved snapshot, FILE.map: where each structure of the state begins" },
    Knob { name: "MINSTREL_TRACE", effect: Effect::Output, what: "the access point's rate control decisions" },
    Knob { name: "M5EMU_ROM", effect: Effect::Output, what: "the directory of the mask ROMs (the ROM's digest is in a snapshot's header)" },
    Knob { name: "HOME", effect: Effect::Output, what: "where ESP-IDF's tools keep the mask ROMs, searched last" },
];

/// The variables of `KNOBS` that may change what a run computes (`Results` or `Exact`) and are
/// set, as `NAME=VALUE`, in the order of the list. The `ESP_EMU_DEBUG_<AREA>` form is output only.
pub fn set() -> Vec<String> {
    #[cfg(target_arch = "wasm32")]
    { Vec::new() }
    #[cfg(not(target_arch = "wasm32"))]
    {
        KNOBS.iter().filter(|k| k.effect != Effect::Output)
            .filter_map(|k| std::env::var_os(k.name).map(|v| format!("{}={}", k.name, v.to_string_lossy())))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_knob_is_named_once() {
        for (i, k) in KNOBS.iter().enumerate() {
            assert!(KNOBS[..i].iter().all(|o| o.name != k.name), "{} twice", k.name);
            assert!(!k.what.is_empty());
        }
    }
}
