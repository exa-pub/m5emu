//! Every environment variable the emulator reads at run time is in `esp_soc::knobs::KNOBS`,
//! with what it may change, so that none changes a run silently: the source of every crate
//! (`src`, test code left out as in tests/architecture.rs) is searched for `env::var("NAME")`,
//! `env::var_os("NAME")` and `option_env!("NAME")`. Variables read only at build time
//! (`option_env!`) are part of the build, which a snapshot's header names, and are listed in
//! `BUILD` here instead, and those only test helpers in `src` read in `TESTS`.
use std::path::{Path, PathBuf};

/// Read at build time: they pin a constant of the build.
const BUILD: &[&str] = &["M5EMU_VERSION", "ESP32SIM_VQ_BUILD", "ESP32SIM_BB_BUILD", "ESP32SIM_DEFER_BUILD", "ESP32SIM_VQ_STRICT"];
/// Read only by test helpers that live in `src` (a run never calls them): `M5EMU_QEMU` by the
/// QEMU oracle of the CPU crates' differential tests (emu-core `oracle.rs`, feature `oracle`).
const TESTS: &[&str] = &["REGTRUTH_BLESS", "M5EMU_QEMU"];

fn sources(p: &Path, out: &mut Vec<PathBuf>) {
    let Ok(d) = std::fs::read_dir(p) else { return };
    let mut entries: Vec<PathBuf> = d.flatten().map(|e| e.path()).collect();
    entries.sort();
    for e in entries {
        let name = e.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if e.is_dir() { if name != "tests" && name != "target" { sources(&e, out) } }
        else if name.ends_with(".rs") && name != "tests.rs" && !name.ends_with("_tests.rs") && name != "build.rs" { out.push(e) }
    }
}

/// The variable names a source file reads outside its test code.
fn reads(text: &str) -> Vec<String> {
    let code = text.split("#[cfg(test)]").next().unwrap_or("");
    let mut found = Vec::new();
    for pat in ["env::var(\"", "env::var_os(\"", "option_env!(\""] {
        for (at, _) in code.match_indices(pat) {
            let rest = &code[at + pat.len()..];
            if let Some(end) = rest.find('"') { found.push(rest[..end].to_string()); }
        }
    }
    found
}

#[test]
fn every_environment_variable_is_a_documented_knob() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    for dir in ["crates", "devices"] { sources(&root.join(dir), &mut files); }
    assert!(files.len() > 100, "found only {} source files under {}", files.len(), root.display());
    let mut unknown = Vec::new();
    for f in &files {
        for name in reads(&std::fs::read_to_string(f).unwrap_or_default()) {
            if !esp_soc::knobs::KNOBS.iter().any(|k| k.name == name) && !BUILD.contains(&name.as_str()) && !TESTS.contains(&name.as_str()) {
                unknown.push(format!("{}: {name}", f.strip_prefix(&root).unwrap_or(f).display()));
            }
        }
    }
    assert!(unknown.is_empty(), "environment variables missing from esp_soc::knobs::KNOBS (say what each changes):\n{}", unknown.join("\n"));
}
