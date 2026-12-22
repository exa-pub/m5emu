//! Serialized snapshots (`--save-snapshot`, `--load-snapshot`): the whole machine — cores,
//! memories, peripherals, the board's chips, the world and a co-processor's machine — in a file,
//! to be loaded into a later run instead of booting again (docs/snapshots.md).
//!
//! A snapshot is loaded into a machine built exactly as the saving run built it: the same
//! emulator, device, ROM, firmware and options. Its header names all of them, and a load that
//! differs in any is refused. Then every part is overwritten in place (`emu_snap`); compiled code
//! is not in the file and is compiled again.
//!
//! The file: `MAGIC`, the format version (u32), the header's length (u32) and its text
//! (`key value` lines, the state's digest among them), then the state.
use std::io::Write;

const MAGIC: &[u8] = b"m5emu snapshot\n";
/// The layout of the file around the state; the state's own layout is the build's.
const FORMAT: u32 = 2;

/// What a machine was built from: one `key value` per line, in a fixed order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Identity(pub Vec<(String, String)>);

impl Identity {
    pub fn new() -> Identity { Identity(Vec::new()) }
    pub fn add(&mut self, key: &str, value: impl Into<String>) { self.0.push((key.to_string(), value.into())); }
    pub fn get(&self, key: &str) -> Option<&str> { self.0.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str()) }
    fn text(&self) -> String { self.0.iter().map(|(k, v)| format!("{k} {v}\n")).collect() }
    fn parse(text: &str) -> Result<Identity, String> {
        text.lines().map(|l| l.split_once(' ').map(|(k, v)| (k.to_string(), v.to_string())).ok_or_else(|| format!("bad header line {l:?}"))).collect::<Result<_, _>>().map(Identity)
    }
    /// Why a machine of this identity cannot take a snapshot of `saved`, if it cannot. The time
    /// of the snapshot is not compared.
    pub fn mismatch(&self, saved: &Identity) -> Option<String> {
        let keys: Vec<&str> = self.0.iter().chain(&saved.0).map(|(k, _)| k.as_str()).filter(|k| *k != "time").collect();
        let mut seen = Vec::new();
        let mut differ = Vec::new();
        for k in keys {
            if seen.contains(&k) { continue; }
            seen.push(k);
            let (a, b) = (self.get(k), saved.get(k));
            if a != b { differ.push(format!("{k}: this run {}, the snapshot {}", a.unwrap_or("-"), b.unwrap_or("-"))); }
        }
        (!differ.is_empty()).then(|| differ.join("; "))
    }
}

/// A hash of bytes for the header (FNV-1a, 64 bits, over 8-byte words): it tells files apart, it
/// is no defence against a file made to collide.
pub fn digest(data: &[u8]) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut words = data.chunks_exact(8);
    for w in &mut words { h = (h ^ u64::from_le_bytes(w.try_into().unwrap())).wrapping_mul(0x0000_0100_0000_01b3); }
    for &b in words.remainder() { h = (h ^ b as u64).wrapping_mul(0x0000_0100_0000_01b3); }
    h = (h ^ data.len() as u64).wrapping_mul(0x0000_0100_0000_01b3);
    format!("{h:016x}")
}

/// This executable: its version and a digest of its bytes, so that a snapshot is loaded only by
/// the build that saved it (another build may model anything differently).
pub fn build_id(version: &str) -> String {
    let exe = std::env::current_exe().ok().and_then(|p| std::fs::read(p).ok());
    format!("{version} {}", exe.as_deref().map_or_else(|| "unknown".to_string(), digest))
}

pub fn write(path: &str, id: &Identity, state: &[u8]) -> Result<(), String> {
    let header = format!("{}state {}\n", id.text(), digest(state));
    let mut out = Vec::with_capacity(MAGIC.len() + 8 + header.len() + state.len());
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&FORMAT.to_le_bytes());
    out.extend_from_slice(&(header.len() as u32).to_le_bytes());
    out.extend_from_slice(header.as_bytes());
    out.extend_from_slice(state);
    // written beside it and renamed, so that a file of this name is always whole
    let tmp = format!("{path}.part");
    let mut f = std::fs::File::create(&tmp).map_err(|e| format!("{tmp}: {e}"))?;
    f.write_all(&out).and_then(|_| f.sync_all()).map_err(|e| format!("{tmp}: {e}"))?;
    std::fs::rename(&tmp, path).map_err(|e| format!("{path}: {e}"))
}

/// The header and the state of a snapshot file.
pub fn read(path: &str) -> Result<(Identity, Vec<u8>), String> {
    let data = std::fs::read(path).map_err(|e| format!("{path}: {e}"))?;
    let rest = data.strip_prefix(MAGIC).ok_or_else(|| format!("{path} is not an m5emu snapshot"))?;
    let word = |at: usize| rest.get(at..at + 4).map(|b| u32::from_le_bytes(b.try_into().unwrap())).ok_or_else(|| format!("{path}: the file ends early"));
    let format = word(0)?;
    if format != FORMAT { return Err(format!("{path}: snapshot format {format}, this emulator reads format {FORMAT}")); }
    let n = word(4)? as usize;
    let header = rest.get(8..8 + n).ok_or_else(|| format!("{path}: the file ends early"))?;
    let mut id = Identity::parse(std::str::from_utf8(header).map_err(|_| format!("{path}: bad header"))?).map_err(|e| format!("{path}: {e}"))?;
    let state = &rest[8 + n..];
    // a damaged state may still load, into a machine that never was
    if id.get("state") != Some(&digest(state)) { return Err(format!("{path}: the file is damaged (its state does not match its digest)")); }
    id.0.retain(|(k, _)| k != "state");
    Ok((id, state.to_vec()))
}

/// `--save-snapshot [SECONDS:]FILE`: where (emulated seconds, the run's end when left out) and to
/// which file.
pub fn parse_save(spec: &str) -> Result<(Option<f64>, String), String> {
    if let Some((at, file)) = spec.split_once(':') {
        if let Ok(t) = at.parse::<f64>() {
            if !t.is_finite() || t < 0.0 { return Err(format!("--save-snapshot {spec}: bad time")); }
            if file.is_empty() { return Err(format!("--save-snapshot {spec}: no file")); }
            return Ok((Some(t), file.to_string()));
        }
    }
    Ok((None, spec.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identities_name_what_differs() {
        let mut a = Identity::new();
        a.add("device", "core2-v1.3");
        a.add("seed", "1");
        a.add("time", "5");
        let mut b = a.clone();
        assert_eq!(a.mismatch(&b), None);
        b.0[1].1 = "2".into();
        b.0[2].1 = "6".into();
        assert_eq!(a.mismatch(&b).unwrap(), "seed: this run 1, the snapshot 2");
        assert_eq!(Identity::parse(&a.text()).unwrap(), a);
    }

    /// A file with any one byte changed, or cut anywhere, is refused, and never panics.
    #[test]
    fn a_damaged_file_is_refused() {
        let path = std::env::temp_dir().join(format!("m5emu-damaged-{}.snap", std::process::id()));
        let path = path.to_str().unwrap();
        let mut id = Identity::new();
        id.add("device", "core2-v1.3");
        id.add("seed", "1");
        write(path, &id, &[7; 100]).unwrap();
        assert_eq!(read(path).unwrap(), (id.clone(), vec![7; 100]));
        let whole = std::fs::read(path).unwrap();
        for at in 0..whole.len() {
            std::fs::write(path, &whole[..at]).unwrap();
            assert!(read(path).is_err(), "cut at {at}");
            for flip in [1, 0x20, 0x80] {
                let mut d = whole.clone();
                d[at] ^= flip;
                std::fs::write(path, &d).unwrap();
                assert!(read(path).map_or(true, |(i, _)| i.mismatch(&id).is_some()), "byte {at} ^ {flip:#x}");
            }
        }
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn the_save_option_takes_a_time_or_only_a_file() {
        assert_eq!(parse_save("2.5:boot.snap").unwrap(), (Some(2.5), "boot.snap".into()));
        assert_eq!(parse_save("boot.snap").unwrap(), (None, "boot.snap".into()));
        assert_eq!(parse_save("dir:x/boot.snap").unwrap(), (None, "dir:x/boot.snap".into()));
        assert!(parse_save("-1:x").is_err());
    }
}
