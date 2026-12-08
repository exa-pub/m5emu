//! With the `embed-rom` feature the mask ROM goes into the binary, so that a released
//! executable needs no files beside it. The ROM is looked for in `$M5EMU_ROM` (a file or the
//! directory holding it) and in `rom/` at the top of the repository (`scripts/fetch-rom.sh`
//! puts it there).
use std::path::PathBuf;

const NAME: &str = "esp32_rev300_rom.elf";

fn main() {
    println!("cargo:rerun-if-env-changed=M5EMU_ROM");
    println!("cargo:rerun-if-env-changed=M5EMU_VERSION");
    if std::env::var_os("CARGO_FEATURE_EMBED_ROM").is_none() { return; }
    let root = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("../..");
    let mut candidates = Vec::new();
    if let Some(p) = std::env::var_os("M5EMU_ROM") { let p = PathBuf::from(p); candidates.push(if p.is_dir() { p.join(NAME) } else { p }); }
    candidates.push(root.join("rom").join(NAME));
    match candidates.iter().find(|p| p.is_file()) {
        Some(p) => {
            let p = p.canonicalize().unwrap();
            println!("cargo:rerun-if-changed={}", p.display());
            println!("cargo:rustc-env=M5EMU_ROM_FILE={}", p.display());
        }
        None => panic!("the embed-rom feature needs {NAME}: run scripts/fetch-rom.sh, or point M5EMU_ROM at it"),
    }
}
