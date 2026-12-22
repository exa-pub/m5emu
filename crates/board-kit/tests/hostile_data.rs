//! Every family's `device.toml` with one thing wrong at a time: an unknown member in every table,
//! a member's name mistyped, a text or a number replaced by nonsense. Each must be refused with
//! an error that names the member or the value, or be one of the texts that may say anything;
//! none may panic, and none may be taken silently for the board it was.
//!
//! Each member is tried in the first few places the files use it; `M5EMU_DATA_FULL=1` tries all.
use board_kit::{data, Family};
use std::collections::{BTreeMap, BTreeSet};
use std::panic::{catch_unwind, AssertUnwindSafe};
use toml::Value;

fn files() -> Vec<(String, String)> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../devices");
    let mut out: Vec<(String, String)> = std::fs::read_dir(&root).unwrap().flatten()
        .flat_map(|v| std::fs::read_dir(v.path().join("src")).into_iter().flatten().flatten())
        .map(|f| f.path().join("device.toml")).filter(|p| p.is_file())
        .map(|p| (p.strip_prefix(&root).unwrap().display().to_string(), std::fs::read_to_string(&p).unwrap())).collect();
    out.sort();
    assert!(out.len() > 100, "{} device files", out.len());
    out
}

/// Parse and build every device of the text: the first thing wrong with it. A hook of the family
/// is not known here, so a board that has one is only checked up to it.
fn load(text: &str) -> Result<(), String> {
    let family: &'static Family = Box::leak(Box::new(Family::parse(text)?));
    for d in &family.devices {
        match data::build(d, &[]) { Err(e) if e.contains("registered by the family") => {} r => { r.map_err(|e| format!("device {:?}: {e}", d.id))?; } }
    }
    Ok(())
}

/// A place in a document: the keys and indices from the top.
#[derive(Clone, Debug)]
enum Step { Key(String), At(usize) }
type Path = Vec<Step>;
fn shown(p: &Path) -> String { p.iter().map(|s| match s { Step::Key(k) => format!(".{k}"), Step::At(i) => format!("[{i}]") }).collect() }
/// The place without its indices: the same member in every entry and file.
fn member(p: &Path) -> String { p.iter().filter_map(|s| match s { Step::Key(k) => Some(k.as_str()), _ => None }).collect::<Vec<_>>().join(".") }

fn walk(v: &Value, at: &mut Path, f: &mut dyn FnMut(&Path, &Value)) {
    f(at, v);
    match v {
        Value::Table(t) => for (k, v) in t { at.push(Step::Key(k.clone())); walk(v, at, f); at.pop(); },
        Value::Array(a) => for (i, v) in a.iter().enumerate() { at.push(Step::At(i)); walk(v, at, f); at.pop(); },
        _ => {}
    }
}
fn at_mut<'a>(v: &'a mut Value, p: &Path) -> &'a mut Value {
    p.iter().fold(v, |v, s| match s { Step::Key(k) => v.get_mut(k.as_str()).unwrap(), Step::At(i) => v.get_mut(*i).unwrap() })
}

/// Text that may say anything here: what a person reads, a part number, a name of its own.
fn free_text(p: &Path) -> bool {
    let m = member(p);
    match m.rsplit('.').next().unwrap() {
        // a bus's or key's kind is one of a few; a port's and a hole's the page styles by, or not
        "kind" => m.contains("ports") || m.contains("holes"),
        "name" => m.starts_with("family") || m.contains("matrix") || m.contains("glass"),
        // what refers to an id refuses one that is not there; one nothing refers to may be anything
        last => ["id", "vendor", "docs", "title", "summary", "label", "color", "guess", "assumed", "part", "module", "package", "aliases", "components", "passive", "pins", "expansion", "palette"].contains(&last),
    }
}

const PINS: &[&str] = &["sda", "scl", "sclk", "mosi", "miso", "mclk", "bclk", "ws", "tx", "rx", "clk", "cmd", "wr", "pclk", "vsync", "href", "xclk", "dc", "busy", "te", "int", "din", "dout", "pin", "speaker", "cs"];

#[derive(Default)]
struct Outcome { silent: BTreeSet<String>, unnamed: BTreeSet<String>, panicked: BTreeSet<String>, tried: usize }
impl Outcome {
    fn load(&mut self, file: &str, v: &Value, what: &str) -> Option<Result<(), String>> {
        let text = toml::to_string(v).unwrap();
        let r = catch_unwind(AssertUnwindSafe(|| load(&text)));
        if r.is_err() { self.panicked.insert(format!("{file}: {what}")); }
        r.ok()
    }
    /// Load `v` with one mutation; the error must mention one of `names`.
    fn refused(&mut self, file: &str, v: &Value, what: &str, names: &[&str]) {
        self.tried += 1;
        match self.load(file, v, what) {
            None => {}
            Some(Ok(())) => { self.silent.insert(format!("{file}: {what}")); }
            Some(Err(e)) => if !names.iter().any(|n| e.contains(n)) { self.unnamed.insert(format!("{file}: {what}: {}", e.replace('\n', " "))); },
        }
    }
}

#[test]
fn a_mistake_anywhere_in_a_device_file_is_refused_by_name() {
    let full = std::env::var_os("M5EMU_DATA_FULL").is_some();
    let wrong: Vec<String> = files().iter().filter_map(|(file, text)| load(text).err().map(|e| format!("{file}: {e}"))).collect();
    assert!(wrong.is_empty(), "the data as it is:\n{}", wrong.join("\n"));
    std::panic::set_hook(Box::new(|_| {}));
    let mut o = Outcome::default();
    let mut seen: BTreeMap<String, usize> = BTreeMap::new();
    // a hook of a family is not known here: its board is only checked up to it (`data/tests.rs`)
    for (file, text) in files().into_iter().filter(|f| !f.1.contains("hook = ")) {
        let doc: Value = toml::from_str(&text).unwrap();
        let mut places: Vec<(Path, Value)> = Vec::new();
        walk(&doc, &mut Vec::new(), &mut |p, v| places.push((p.clone(), v.clone())));
        for (p, v) in &places {
            let m = member(p);
            let last = m.rsplit('.').next().unwrap().to_string();
            let n = seen.entry(m.clone()).or_default();
            *n += 1;
            if !full && *n > 4 { continue; }
            let set = |new: Value| { let mut d = doc.clone(); *at_mut(&mut d, p) = new; d };
            match v {
                Value::Table(t) => {
                    let table = |f: &dyn Fn(&mut toml::Table)| { let mut d = doc.clone(); f(if p.is_empty() { d.as_table_mut().unwrap() } else { at_mut(&mut d, p).as_table_mut().unwrap() }); d };
                    o.refused(&file, &table(&|t| { t.insert("zz_unknown".into(), Value::Integer(1)); }), &format!("an unknown member in {}", shown(p)), &["zz_unknown"]);
                    for k in t.keys() {
                        let typo = format!("{k}x");
                        // an error about what is now missing is as good as one about the typo
                        o.refused(&file, &table(&|t| { let v = t.remove(k).unwrap(); t.insert(typo.clone(), v); }), &format!("{}.{k} mistyped", shown(p)), &[&typo, k]);
                    }
                }
                Value::String(s) if free_text(p) => { o.load(&file, &set(Value::String("zz".into())), &format!("{} = \"zz\" (was {s:?})", shown(p))); }
                Value::String(s) => for bad in ["zz-nonsense", ""] {
                    // no chip is a part without a model
                    if bad.is_empty() && last == "chip" { continue; }
                    o.refused(&file, &set(Value::String(bad.into())), &format!("{} = {bad:?} (was {s:?})", shown(p)), &["zz-nonsense", "\"\"", "empty", &last]);
                },
                Value::Integer(_) | Value::Float(_) => {
                    // whatever a number means, a wrong one is refused or taken, never a panic
                    for bad in [Value::Integer(-1), Value::Integer(0), Value::Integer(63), Value::Integer(200), Value::Integer(255), Value::Integer(65_535), Value::Integer(i64::MAX), Value::Float(f64::NAN), Value::Float(-1e300)] {
                        o.load(&file, &set(bad.clone()), &format!("{} = {bad}", shown(p)));
                    }
                    if m.contains("wiring") && PINS.contains(&last.as_str()) { o.refused(&file, &set(Value::Integer(63)), &format!("{} = 63", shown(p)), &["63"]); }
                }
                Value::Boolean(_) => o.refused(&file, &set(Value::Integer(1)), &format!("{} = 1", shown(p)), &["bool", "omit"]),
                _ => {}
            }
        }
    }
    let _ = std::panic::take_hook();
    let list = |s: &BTreeSet<String>| s.iter().take(50).map(|l| l.chars().take(300).collect::<String>()).collect::<Vec<_>>().join("\n  ");
    println!("{} mistakes, {} members", o.tried, seen.len());
    assert!(o.panicked.is_empty(), "{} mutations panic:\n  {}", o.panicked.len(), list(&o.panicked));
    assert!(o.silent.is_empty(), "{} of {} mistakes are taken silently:\n  {}", o.silent.len(), o.tried, list(&o.silent));
    assert!(o.unnamed.is_empty(), "{} of {} errors do not name the mistake:\n  {}", o.unnamed.len(), o.tried, list(&o.unnamed));
}
