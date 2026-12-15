//! With the `embed-rom` feature the mask ROMs go into the binary, so that a released
//! executable needs no files beside it. They are looked for in `$M5EMU_ROM` (the directory
//! holding them) and in `rom/` at the top of the repository (`scripts/fetch-rom.sh` puts them
//! there). Without the feature the list is empty.
use std::path::PathBuf;

/// The ROM of every SoC the emulator builds (`Soc::ROM_ELF`).
const NAMES: &[&str] = &["esp32_rev300_rom.elf", "esp32s3_rev0_rom.elf", "esp32c3_rev3_rom.elf", "esp32c6_rev0_rom.elf", "esp32c5_rev100_rom.elf", "esp32p4_rev0_rom.elf", "esp32p4_rev300_rom.elf", "esp32s31_rev0_rom.elf"];

fn main() {
    println!("cargo:rerun-if-env-changed=M5EMU_ROM");
    println!("cargo:rerun-if-env-changed=M5EMU_VERSION");
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("embedded_roms.rs");
    let mut code = String::from("const EMBEDDED_ROMS: &[(&str, &[u8])] = &[\n");
    if std::env::var_os("CARGO_FEATURE_EMBED_ROM").is_some() {
        let root = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("../..");
        let mut dirs = Vec::new();
        if let Some(p) = std::env::var_os("M5EMU_ROM") { let p = PathBuf::from(p); dirs.push(if p.is_dir() { p } else { p.parent().map(PathBuf::from).unwrap_or_default() }); }
        dirs.push(root.join("rom"));
        for name in NAMES {
            let Some(p) = dirs.iter().map(|d| d.join(name)).find(|p| p.is_file()) else {
                panic!("the embed-rom feature needs {name}: run scripts/fetch-rom.sh, or point M5EMU_ROM at the directory holding it")
            };
            let p = p.canonicalize().unwrap();
            println!("cargo:rerun-if-changed={}", p.display());
            code += &format!("    ({name:?}, include_bytes!({:?})),\n", p.display().to_string());
        }
    }
    code += "];\n";
    std::fs::write(out, code).unwrap();
}
