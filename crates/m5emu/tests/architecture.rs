//! The layering rules of CLAUDE.md, checked on the source tree:
//!
//! 1. Crate dependencies (every dependency table of each `Cargo.toml`): the core and SoC crates
//!    depend on no chip, board kit, device or executable crate; the world on no SoC, chip, board
//!    kit or device; the chips on no SoC, board kit, device or executable; the board kit on no
//!    SoC, device or executable; a device on no SoC or executable.
//! 2. The core and SoC crates implement no board and no chip: no `impl … BoardModel for` or
//!    `impl … I2cDevice for` in their `src` outside test code, except the null board `NoBoard`
//!    the machine starts with and the plain register file `Reg8Device`.
//! 3. The code of the core and SoC crates (`src`, comments left out) names no device: no device
//!    id or alias in a string, no vendor in an identifier or a string.
//! 4. The board kit (`src`) and the page (`web/`) are device-neutral: outside comments they name
//!    no device id, alias or vendor.
//!
//! Device ids, aliases and vendors come from every `devices/*/src/*/device.toml`. Ids that are
//! plain words ("fire", "box", "core") cannot be told from ordinary code, so only ids of four or
//! more characters with a digit or a hyphen are looked for; vendors of five or more letters
//! (spaces and hyphens dropped), except "Espressif", the SoCs' own maker, and the placeholders
//! "Generic" and "Unbranded". Test code is skipped: files named `tests.rs` or `*_tests.rs`, and
//! everything after the first `#[cfg(test)]` line of a file (an approximation: test modules sit
//! at the end of a file here). `ALLOWED` lists the known exceptions with their reasons.
//!
//! `M5EMU_ARCH_ROOT` points the check at another checkout (to see it fail on an old tree).
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// (path suffix of a `Cargo.toml` or source file, what it names, why it may).
const ALLOWED: &[(&str, &str, &str)] = &[
    ("crates/world/Cargo.toml", "esp-periph", "WPA2's crypto (AES, SHA, PBKDF2) is the SoC IP's; the world names no SoC through it (risks.md R16)"),
    ("crates/core/esp-soc/src/audio.rs", "BoardModel for", "`audio::testing::HalfVolume` is a fixture the SoCs' tests of their audio outputs share (an amplifier at half volume on one pin), no device"),
    ("crates/board-kit/src/data/registry.rs", "waveshare", "the chip `waveshare_dsi_mcu` (a display board's microcontroller) is named after its maker, as its directory in crates/chips is: the registry names chips, not boards"),
];

fn root() -> PathBuf {
    std::env::var_os("M5EMU_ARCH_ROOT").map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."))
}

fn read(p: &Path) -> String { std::fs::read_to_string(p).unwrap_or_default() }

fn dirs(p: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(p).map(|d| d.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect()).unwrap_or_default();
    v.sort();
    v
}

fn files(p: &Path, ext: &[&str], out: &mut Vec<PathBuf>) {
    let Ok(d) = std::fs::read_dir(p) else { return };
    let mut entries: Vec<PathBuf> = d.flatten().map(|e| e.path()).collect();
    entries.sort();
    for e in entries {
        if e.is_dir() { files(&e, ext, out) } else if e.extension().and_then(|x| x.to_str()).is_some_and(|x| ext.contains(&x)) { out.push(e) }
    }
}

fn rel(root: &Path, p: &Path) -> String {
    p.strip_prefix(root).unwrap_or(p).to_string_lossy().replace('\\', "/")
}

fn allowed(path: &str, what: &str) -> bool { ALLOWED.iter().any(|(p, w, _)| path.ends_with(p) && *w == what) }

/// The package name and every dependency name of a `Cargo.toml` (all dependency tables).
fn manifest(p: &Path) -> (String, Vec<String>) {
    let mut name = String::new();
    let mut deps = Vec::new();
    let mut section = String::new();
    for line in read(p).lines() {
        let l = line.trim();
        if l.starts_with('[') { section = l.trim_matches(|c| c == '[' || c == ']').to_string(); continue }
        let Some((key, _)) = l.split_once('=') else { continue };
        let key = key.trim();
        if section == "package" && key == "name" { name = l.split('"').nth(1).unwrap_or("").to_string(); }
        if section.ends_with("dependencies") && !key.starts_with('#') {
            deps.push(key.split('.').next().unwrap().trim_matches('"').to_string());
        }
    }
    (name, deps)
}

/// Device ids and aliases worth looking for, and vendor names (lower case, letters and digits).
fn devices(root: &Path) -> (BTreeSet<String>, BTreeSet<String>) {
    let (mut ids, mut vendors) = (BTreeSet::new(), BTreeSet::new());
    let mut tomls = Vec::new();
    files(&root.join("devices"), &["toml"], &mut tomls);
    for t in tomls.iter().filter(|t| t.file_name().is_some_and(|n| n == "device.toml")) {
        for line in read(t).lines() {
            let l = line.trim_start();
            let quoted = || l.split('"').skip(1).step_by(2).map(str::to_string).collect::<Vec<_>>();
            if l.starts_with("id ") || l.starts_with("id=") || l.starts_with("aliases") {
                for id in quoted() {
                    if id.len() >= 4 && id.chars().any(|c| c.is_ascii_digit() || c == '-') { ids.insert(id.to_lowercase()); }
                }
            } else if l.starts_with("vendor") {
                for v in quoted() {
                    let v: String = v.to_lowercase().chars().filter(|c| c.is_ascii_alphanumeric()).collect();
                    if v.len() >= 5 && !["espressif", "generic", "unbranded"].contains(&v.as_str()) { vendors.insert(v); }
                }
            }
        }
    }
    (ids, vendors)
}

/// Source text without comments, and the contents of its string literals. `kind` is "rust",
/// "js" (also CSS) or "html".
fn strip(src: &str, kind: &str) -> (String, Vec<String>) {
    let b: Vec<char> = src.chars().collect();
    let (mut code, mut strings) = (String::new(), Vec::new());
    let mut i = 0;
    let quotes: &[char] = if kind == "rust" { &['"'] } else { &['"', '\'', '`'] };
    while i < b.len() {
        let c = b[i];
        let next = b.get(i + 1).copied();
        if kind == "html" && b[i..].starts_with(&['<', '!', '-', '-']) {
            while i < b.len() && !b[i..].starts_with(&['-', '-', '>']) { i += 1; }
            i += 3;
        } else if kind != "html" && c == '/' && next == Some('/') {
            while i < b.len() && b[i] != '\n' { i += 1; }
        } else if kind != "html" && c == '/' && next == Some('*') {
            let mut depth = 0;
            while i < b.len() {
                if b[i] == '/' && b.get(i + 1) == Some(&'*') { depth += 1; i += 2; }
                else if b[i] == '*' && b.get(i + 1) == Some(&'/') { depth -= 1; i += 2; if depth == 0 || kind != "rust" { break } }
                else { i += 1; }
            }
        } else if kind == "rust" && c == 'r' && (next == Some('"') || next == Some('#')) && (i == 0 || !(b[i - 1].is_alphanumeric() || b[i - 1] == '_')) {
            // a raw string: r"…", r#"…"#
            let mut j = i + 1;
            let mut hashes = 0;
            while b.get(j) == Some(&'#') { hashes += 1; j += 1; }
            if b.get(j) != Some(&'"') { code.push(c); i += 1; continue }
            let end: Vec<char> = std::iter::once('"').chain(std::iter::repeat_n('#', hashes)).collect();
            let start = j + 1;
            let mut k = start;
            while k < b.len() && !b[k..].starts_with(&end) { k += 1; }
            strings.push(b[start..k.min(b.len())].iter().collect());
            code.push_str("\"\"");
            i = k + end.len();
        } else if kind == "rust" && c == '\'' {
            // a char literal ('x', '\n', '\u{..}') or a lifetime
            if next == Some('\\') {
                let mut k = i + 2;
                while k < b.len() && b[k] != '\'' { k += 1; }
                code.push_str("' '");
                i = k + 1;
            } else if b.get(i + 2) == Some(&'\'') { code.push_str("' '"); i += 3; }
            else { code.push(c); i += 1; }
        } else if quotes.contains(&c) {
            let mut k = i + 1;
            let mut s = String::new();
            while k < b.len() && b[k] != c {
                if b[k] == '\\' { k += 1; }
                if k < b.len() { s.push(b[k]); }
                k += 1;
            }
            strings.push(s);
            code.push_str("\"\"");
            i = k + 1;
        } else { code.push(c); i += 1; }
    }
    (code, strings)
}

/// Whether `needle` occurs in `hay` (both lower case) with no letter, digit, `-` or `_` around it.
fn whole(hay: &str, needle: &str) -> bool {
    let inner = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
    hay.match_indices(needle).any(|(i, _)| {
        !hay[..i].chars().next_back().is_some_and(inner) && !hay[i + needle.len()..].chars().next().is_some_and(inner)
    })
}

/// Identifiers of code (strings and comments already removed), lower case with `_` dropped.
fn identifiers(code: &str) -> BTreeSet<String> {
    code.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).filter(|w| !w.is_empty())
        .map(|w| w.to_lowercase().replace('_', "")).collect()
}

/// Test code is not the crate's model of hardware.
fn non_test(path: &Path, src: &str) -> Option<String> {
    let name = path.file_name()?.to_str()?;
    if name == "tests.rs" || name.ends_with("_tests.rs") { return None }
    let mut out = String::new();
    for line in src.lines() {
        if line.trim() == "#[cfg(test)]" { break }
        out.push_str(line);
        out.push('\n');
    }
    Some(out)
}

fn layer_crates(root: &Path) -> Vec<(String, PathBuf)> {
    let mut v = Vec::new();
    for (layer, dir) in [("core", "crates/core"), ("soc", "crates/soc")] {
        for d in dirs(&root.join(dir)) { if d.join("Cargo.toml").exists() { v.push((layer.to_string(), d)); } }
    }
    for (layer, dir) in [("world", "crates/world"), ("chips", "crates/chips"), ("board-kit", "crates/board-kit"), ("m5emu", "crates/m5emu")] {
        v.push((layer.to_string(), root.join(dir)));
    }
    for d in dirs(&root.join("devices")) { if d.join("Cargo.toml").exists() { v.push(("device".to_string(), d)); } }
    v
}

fn violations(root: &Path) -> Vec<String> {
    let mut bad = Vec::new();
    let crates = layer_crates(root);
    let names = |layer: &str| -> BTreeSet<String> {
        crates.iter().filter(|(l, _)| l == layer).map(|(_, d)| manifest(&d.join("Cargo.toml")).0).collect()
    };
    let (soc, devices_, chips) = (names("soc"), names("device"), names("chips"));
    let one = |s: &str| BTreeSet::from([s.to_string()]);
    let union = |sets: &[&BTreeSet<String>]| -> BTreeSet<String> { sets.iter().flat_map(|s| s.iter().cloned()).collect() };
    let (board_kit, m5emu) = (one("board-kit"), one("m5emu"));

    // 1. dependencies
    for (layer, dir) in &crates {
        let forbidden = match layer.as_str() {
            "core" | "soc" => union(&[&chips, &board_kit, &devices_, &m5emu]),
            "world" => union(&[&soc, &chips, &board_kit, &devices_, &m5emu]),
            "chips" => union(&[&soc, &board_kit, &devices_, &m5emu]),
            "board-kit" => union(&[&soc, &devices_, &m5emu]),
            "device" => union(&[&soc, &m5emu]),
            _ => continue,
        };
        let path = dir.join("Cargo.toml");
        let (name, deps) = manifest(&path);
        let p = rel(root, &path);
        for d in deps.iter().filter(|d| forbidden.contains(*d) || (layer == "world" && *d == "esp-periph")) {
            if !allowed(&p, d) { bad.push(format!("{p}: {name} ({layer}) depends on {d}")); }
        }
    }

    let (ids, vendors) = devices(root);
    // 2, 3: the core and SoC crates
    for (layer, dir) in crates.iter().filter(|(l, _)| l == "core" || l == "soc") {
        let mut srcs = Vec::new();
        files(&dir.join("src"), &["rs"], &mut srcs);
        for f in srcs {
            let p = rel(root, &f);
            let Some(src) = non_test(&f, &read(&f)) else { continue };
            let (code, strings) = strip(&src, "rust");
            for (n, line) in code.lines().enumerate() {
                let t = line.split_whitespace().collect::<Vec<_>>().join(" ");
                for (iface, null, what) in [("BoardModel for ", "NoBoard", "board"), ("I2cDevice for ", "Reg8Device", "chip")] {
                    let Some(at) = t.find(iface) else { continue };
                    if t[..at].contains("impl") && !t[at + iface.len()..].starts_with(null) && !allowed(&p, iface.trim()) {
                        bad.push(format!("{p}:{}: a {layer} crate implements a {what}: {}", n + 1, line.trim()));
                    }
                }
            }
            for s in &strings {
                let s = s.to_lowercase();
                for id in ids.iter().filter(|id| whole(&s, id)) { if !allowed(&p, id) { bad.push(format!("{p}: device id {id:?} in a string")); } }
                for v in vendors.iter().filter(|v| s.contains(v.as_str())) { if !allowed(&p, v) { bad.push(format!("{p}: vendor {v:?} in a string")); } }
            }
            for ident in identifiers(&code) {
                for v in vendors.iter().filter(|v| ident.contains(v.as_str())) { if !allowed(&p, v) { bad.push(format!("{p}: vendor {v:?} in identifier {ident}")); } }
            }
        }
    }
    // 4: the board kit and the page
    let mut neutral = Vec::new();
    files(&root.join("crates/board-kit/src"), &["rs"], &mut neutral);
    files(&root.join("web"), &["js", "html", "css"], &mut neutral);
    for f in neutral {
        let p = rel(root, &f);
        let kind = match f.extension().and_then(|x| x.to_str()) { Some("rs") => "rust", Some("html") => "html", _ => "js" };
        let Some(src) = (if kind == "rust" { non_test(&f, &read(&f)) } else { Some(read(&f)) }) else { continue };
        let (code, strings) = strip(&src, kind);
        let text = (code + "\n" + &strings.join("\n")).to_lowercase();
        let squeezed: String = text.chars().filter(|c| c.is_ascii_alphanumeric() || c.is_whitespace()).collect();
        for id in ids.iter().filter(|id| whole(&text, id)) { if !allowed(&p, id) { bad.push(format!("{p}: names device {id:?}")); } }
        for v in vendors.iter().filter(|v| squeezed.contains(v.as_str())) { if !allowed(&p, v) { bad.push(format!("{p}: names vendor {v:?}")); } }
    }
    bad
}

#[test]
fn the_layers_keep_to_their_rules() {
    let root = root();
    assert!(root.join("devices").is_dir(), "no devices directory under {}", root.display());
    let (ids, vendors) = devices(&root);
    assert!(ids.len() > 100 && vendors.len() > 20, "device ids and vendors were read: {} and {}", ids.len(), vendors.len());
    let bad = violations(&root);
    assert!(bad.is_empty(), "architecture rules broken (see crates/m5emu/tests/architecture.rs):\n{}", bad.join("\n"));
}

#[test]
fn the_check_sees_what_it_looks_for() {
    let (code, strings) = strip("let a = \"Esp32-S3-Box-3\"; // \"waveshare\"\n/* M5Stack */ struct WaveshareCam; let c = '\"'; fn f<'a>() {}", "rust");
    assert_eq!(strings, ["Esp32-S3-Box-3"]);
    assert!(!code.contains("waveshare") && !code.contains("M5Stack") && code.contains("WaveshareCam") && code.contains("fn f<'a>"));
    assert!(whole("board esp32-s3-box-3 here", "esp32-s3-box-3"));
    assert!(!whole("esp32-s3-box-3b", "esp32-s3-box-3") && !whole("my-esp32-s3-box-3", "esp32-s3-box-3"));
    let (code, strings) = strip("<!-- M5Stack --><b>x</b><script>const u = `ws://${h}/ws`; // Waveshare\n</script>", "html");
    assert!(!code.contains("M5Stack") && code.contains("<b>x</b>") && strings == ["ws://${h}/ws"]);
    let (code, strings) = strip("const u = `ws://${h}/ws`; // Waveshare\nx = 'it''s'", "js");
    assert!(!code.contains("Waveshare") && strings[0] == "ws://${h}/ws");
    assert_eq!(identifiers("impl BoardModel for Waveshare_Cam {}").into_iter().collect::<Vec<_>>(), ["boardmodel", "for", "impl", "wavesharecam"]);
}
