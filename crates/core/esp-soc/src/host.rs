//! The few host services the SoC needs that differ between a native process and a browser.
//! Natively they come from `std`; in the wasm build the JS glue supplies them before each run slice.

#[cfg(target_arch = "wasm32")]
static UNIX_MS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Wall-clock time as milliseconds since the Unix epoch (what the emulated SNTP server hands out).
pub fn unix_time_ms() -> u64 {
    #[cfg(target_arch = "wasm32")]
    { UNIX_MS.load(std::sync::atomic::Ordering::Relaxed) }
    #[cfg(not(target_arch = "wasm32"))]
    { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0) }
}

/// Wasm glue: publish the browser's `Date.now()`.
#[cfg(target_arch = "wasm32")]
pub fn set_unix_time_ms(ms: u64) { UNIX_MS.store(ms, std::sync::atomic::Ordering::Relaxed); }

/// `path` taken relative to `dir` and resolved, links followed: an existing file inside `dir`,
/// or why not. An absolute path or `..` is accepted only when it still ends inside.
pub fn confine(dir: &std::path::Path, path: &str) -> Result<std::path::PathBuf, String> {
    let root = std::fs::canonicalize(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let file = root.join(path).canonicalize().map_err(|e| format!("{path}: {e}"))?;
    if !file.starts_with(&root) { return Err(format!("{path}: outside {}, the directory files may come from (--files)", root.display())); }
    if !file.is_file() { return Err(format!("{path}: not a file")); }
    Ok(file)
}

#[cfg(test)]
mod tests {
    #[cfg(unix)]
    #[test]
    fn confined_paths_stay_inside_their_directory() {
        let base = std::env::temp_dir().join(format!("esp-soc-confine-{}", std::process::id()));
        let dir = base.join("files");
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::write(base.join("secret.img"), b"x").unwrap();
        std::fs::write(dir.join("sub/card.img"), b"x").unwrap();
        std::os::unix::fs::symlink("../secret.img", dir.join("leak.img")).unwrap();
        std::os::unix::fs::symlink("sub/card.img", dir.join("alias.img")).unwrap();
        let ok = |p: &str| super::confine(&dir, p);
        assert!(ok("sub/card.img").is_ok());
        assert!(ok("alias.img").is_ok(), "a link that stays inside");
        assert!(ok("sub/../sub/card.img").is_ok());
        assert!(ok(dir.join("sub/card.img").to_str().unwrap()).is_ok(), "an absolute path inside");
        for bad in ["../secret.img", "leak.img", "/etc/passwd", base.join("secret.img").to_str().unwrap(), "sub", "missing.img"] {
            assert!(ok(bad).is_err(), "{bad}");
        }
        std::fs::remove_dir_all(&base).unwrap();
    }
}
