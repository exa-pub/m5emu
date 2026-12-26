//! The devices the emulator knows. Each vendor is a crate under `devices/` with one module per
//! family; a new vendor is a dependency in this crate's Cargo.toml and a line here.
use board_kit::Device;

pub fn all() -> Vec<Device> {
    let mut v = Vec::new();
    v.extend(m5stack::devices());
    v.extend(waveshare::devices());
    v.extend(espressif::devices());
    v.extend(lilygo::devices());
    v.extend(dfrobot::devices());
    v.extend(seeed::devices());
    v.extend(nabucasa::devices());
    v.extend(guition::devices());
    v.extend(spotpear::devices());
    v.extend(raspiaudio::devices());
    v.extend(freenove::devices());
    v.extend(nologo::devices());
    v.extend(genjutech::devices());
    v.extend(generic::devices());
    v.extend(wireless_tag::devices());
    v.extend(minsi::devices());
    v.extend(nulllab::devices());
    v.extend(lceda::devices());
    v.extend(movecall::devices());
    v.extend(magiclick::devices());
    v.extend(kevin::devices());
    v.extend(doit::devices());
    v.extend(diy::devices());
    v.extend(du::devices());
    v.extend(lckfb::devices());
    v.extend(rymcu::devices());
    v.extend(xorigin::devices());
    v.extend(yunliao::devices());
    v.extend(wdmomo::devices());
    v.extend(lcdwiki::devices());
    v.extend(xmini::devices());
    v.extend(alientek::devices());
    v.extend(mixgo::devices());
    v.extend(maza_ai::devices());
    v.extend(cyberai::devices());
    v.extend(folotoy::devices());
    v.extend(jiuchuan::devices());
    v.extend(chd::devices());
    v.extend(wk::devices());
    v.extend(zhengchen::devices());
    v.extend(zectrix::devices());
    v.extend(futureproofhomes::devices());
    v.extend(onju::devices());
    v.extend(qebabe::devices());
    v.extend(xiaozhi_vietnam::devices());
    v.extend(assistant_core::devices());
    v.extend(labplus::devices());
    board_kit::data::from_disk(v)
}

/// A device by its id or one of its other names, case ignored, or one described by a file:
/// `FILE.toml` (its first device) or `FILE.toml:ID`, the schema of a family's `device.toml`.
pub fn find(name: &str) -> Result<Device, String> {
    let (file, id) = match name.rsplit_once(':') { Some((f, id)) if f.ends_with(".toml") => (f, Some(id)), _ => (name, None) };
    if !file.ends_with(".toml") {
        return all().into_iter().find(|d| d.is_named(name)).ok_or_else(|| format!("unknown device {name} (--list-devices)"));
    }
    let text = std::fs::read_to_string(file).map_err(|e| format!("{file}: {e}"))?;
    let family: &'static board_kit::Family = Box::leak(Box::new(board_kit::Family::parse(&text).map_err(|e| format!("{file}: {e}"))?));
    let info = family.devices.iter().find(|d| id.is_none_or(|id| d.id.eq_ignore_ascii_case(id))).ok_or_else(|| format!("{file}: no device {}", id.unwrap_or_default()))?;
    if info.wiring.is_none() { return Err(format!("{file}: {} has no [wiring]", info.id)); }
    board_kit::data::build(info, &[]).map_err(|e| format!("{file}: {}: {e}", info.id))?;
    Ok(Device { info, build: Box::new(move || board_kit::data::build(info, &[]).expect("built once already")) })
}

/// `m5emu --wiring`: the wiring of device `name` as JSON, or of every device (`all`) as an array.
pub fn wiring(name: &str) -> Result<String, String> {
    let value = if name == "all" {
        serde_json::Value::Array(all().iter().map(|d| board_kit::data::wiring_json(d.info)).collect())
    } else {
        board_kit::data::wiring_json(find(name)?.info)
    };
    serde_json::to_string_pretty(&value).map_err(|e| e.to_string())
}

/// `m5emu --probe`: the fingerprint (`board_kit::probe`) of each device `names` lists (ids or
/// aliases, comma-separated, or `all`), one JSON object a line.
pub fn probe(names: &str) -> Result<String, String> {
    let all = all();
    let chosen: Vec<&Device> = if names == "all" { all.iter().collect() } else {
        names.split(',').map(|n| all.iter().find(|d| d.is_named(n)).ok_or_else(|| format!("unknown device {n} (--list-devices)"))).collect::<Result<_, _>>()?
    };
    Ok(chosen.iter().map(|d| board_kit::probe::fingerprint(&*d.build).to_string() + "\n").collect())
}

pub fn list() -> String {
    all().iter().map(|d| format!("{:<12} {} — {}\n", d.info.id, d.info.title, d.info.summary)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names_are_unique_and_every_device_builds() {
        let devices = all();
        let mut names: Vec<String> = devices.iter().flat_map(|d| std::iter::once(&d.info.id).chain(d.info.aliases.iter())).map(|n| n.to_ascii_lowercase()).collect();
        let count = names.len();
        names.sort(); names.dedup();
        assert_eq!(names.len(), count, "a name is used twice");
        for d in &devices {
            let board = (d.build)();
            assert_eq!(board.info.id, d.info.id);
            assert!(find(d.id()).is_ok());
        }
        assert_eq!(find("CORE2").unwrap().id(), "core2-v1.3");
    }

    /// Every device built from data: its wiring builds, no two chips share an address on a bus,
    /// every named line is used, every key of its look is wired, and each switched supply or
    /// reset line, held off or asserted, takes away what it feeds.
    #[test]
    fn every_device_built_from_data_holds_its_wiring() {
        let mut checked = 0;
        for d in all().iter().filter(|d| d.info.wiring.is_some()) {
            let (id, spec) = (d.id(), d.info.wiring.as_ref().unwrap());
            let b = board_kit::data::build(d.info, &[]).or_else(|e| if e.contains("no hook") { Ok((d.build)()) } else { Err(e) }).unwrap_or_else(|e| panic!("{id}: {e}"));
            for bus in &b.i2c {
                let mut a = bus.addresses();
                let n = a.len();
                a.sort(); a.dedup();
                assert_eq!(a.len(), n, "{id}: two chips at one address on the bus {}/{}", bus.sda, bus.scl);
            }
            // a named line nothing refers to is a mistake in the data
            let text = format!("{:?}", (&spec.part, &spec.outputs, &spec.input, &spec.load));
            let used: Vec<&String> = spec.lines.keys().filter(|n| text.contains(&format!("\"{n}\"")) || spec.lines.values().any(|l| format!("{l:?}").contains(&format!("\"{n}\"")))).collect();
            for n in spec.lines.keys() { assert!(n == "powered" || n == "backlight" || used.contains(&n), "{id}: line {n} is not used"); }
            for k in &d.info.look.keys {
                let wired = spec.key.iter().any(|w| w.id == k.id) || (k.touch.is_some()) || (k.id == "power" && b.pmic.is_some());
                assert!(wired, "{id}: key {} of the look is not wired", k.id);
            }
            for p in &spec.part {
                for (what, line, asserted) in [("supply", &p.supply, false), ("reset", &p.reset, true)] {
                    let Some(board_kit::data::Line::Name(name)) = line else { continue };
                    if !spec.lines.contains_key(name) { continue; }
                    let mut b = (d.build)();
                    assert!(b.force_line(name, Some(asserted)), "{id}: {name}");
                    let r = &b.rails;
                    let gone = match (what, p.chip.as_str()) {
                        ("supply", "sdcard") => !r.card_power,
                        ("reset", _) if b.touch.is_some() && p.id == "touch" => r.touch_reset,
                        (_, _) if p.dc.is_some() || p.chip == "ssd1306" => if asserted { r.panel_reset } else { !r.panel_power },
                        (_, _) if p.din.is_some() => !r.audio_in_power,
                        (_, _) if p.dout.is_some() => !r.audio_out_power,
                        // an analog stage's lines silence only what comes out of it (board-kit's
                        // `an_amplifier_s_lines_never_reset_the_codec`)
                        (_, _) if p.after.is_some() => r.audio_out_power,
                        _ => true,
                    };
                    assert!(gone, "{id}: {} {what} {name} held {} but its part still gets it: {r:?}", p.id, if asserted { "asserted" } else { "off" });
                }
                if let Some(board_kit::data::Line::Name(name)) = &p.backlight {
                    if spec.lines.contains_key(name) {
                        let mut b = (d.build)();
                        b.force_line(name, Some(false));
                        assert_eq!(b.rails.backlight, 0.0, "{id}: backlight {name} held off");
                    }
                }
            }
            checked += 1;
        }
        assert!(checked >= 9, "{checked} devices built from data");
    }

    /// Pads 34 to 39 of the ESP32 have no pull of their own: a key there reads its resting level
    /// only from a resistor of the board, and on every chip a key held changes the level.
    #[test]
    fn a_key_rests_at_the_other_level_than_held() {
        use esp_soc::BoardModel as _;
        let (mut keys, mut input_only) = (0, 0);
        for d in all() {
            let mut b = (d.build)();
            for k in b.keys.iter().filter(|k| k.expander.is_none() && k.pin < 64).map(|k| (k.id, k.pin)).collect::<Vec<_>>() {
                let (id, (name, pin)) = (d.id(), k);
                assert_eq!(b.level_of(pin), Some(true), "{id}: key {name} on GPIO {pin} is open and nothing pulls it up");
                b.host_command(&esp_soc::json::parse_json(&format!(r#"{{"t":"key","name":"{name}","down":true}}"#)).unwrap()).unwrap();
                assert_eq!(b.level_of(pin), Some(false), "{id}: key {name} on GPIO {pin} is held");
                b.host_command(&esp_soc::json::parse_json(&format!(r#"{{"t":"key","name":"{name}","down":false}}"#)).unwrap()).unwrap();
                keys += 1;
                input_only += usize::from(d.info.chip.soc == "esp32" && (34..40).contains(&pin));
            }
            // the keys to the supply are lines of the wiring
            for k in d.info.wiring.iter().flat_map(|w| &w.key).filter(|k| k.active.is_some_and(|l| l.high()) && !k.toggle) {
                if let Some(pin) = k.pin { assert_eq!(b.level_of(pin), Some(false), "{}: key {} on GPIO {pin} is open and nothing pulls it down", d.id(), k.id); keys += 1; }
            }
        }
        assert!(keys > 400 && input_only > 20, "{keys} keys, {input_only} on input-only pads");
    }

    #[test]
    fn the_wiring_prints_as_json() {
        let all: serde_json::Value = serde_json::from_str(&wiring("all").unwrap()).unwrap();
        assert_eq!(all.as_array().unwrap().len(), super::all().len());
        let core2: serde_json::Value = serde_json::from_str(&wiring("core2-v1.1").unwrap()).unwrap();
        let parts = core2["wiring"]["part"].as_array().unwrap();
        assert!(parts.iter().any(|p| p["chip"] == "axp2101" && p["address"] == 0x34));
        assert_eq!(core2["wiring"]["lines"]["lcd_reset"]["from"], "pmic.aldo2");
        assert_eq!(core2["screen_rotation"], 0);
        // a screenshot shows the panel's own picture: this board's stands upside down in its case
        let pyramid: serde_json::Value = serde_json::from_str(&wiring("atoms3r-echo-pyramid").unwrap()).unwrap();
        assert_eq!(pyramid["screen_rotation"], 180);
    }

    /// A family whose README says its echo reference is "wired in the model" builds at least one
    /// device with inputs wired to the speaker path, and a family that wires one says so.
    #[test]
    fn wired_echo_references_match_the_readmes() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../devices");
        let mut families = 0;
        for vendor in std::fs::read_dir(&root).unwrap().flatten() {
            let Ok(dirs) = std::fs::read_dir(vendor.path().join("src")) else { continue };
            for dir in dirs.flatten() {
                let (Ok(toml), Ok(readme)) = (std::fs::read_to_string(dir.path().join("device.toml")), std::fs::read_to_string(dir.path().join("README.md"))) else { continue };
                let ids = toml.lines().filter_map(|l| l.strip_prefix("id = \"").and_then(|r| r.split('"').next()));
                let wired = ids.filter_map(|i| find(i).ok()).any(|d| (d.build)().audio_references().iter().any(|r| r.2 != 0));
                let says = readme.split_whitespace().collect::<Vec<_>>().join(" ").contains("wired in the model");
                assert_eq!(wired, says, "{}: the README {} a wired echo reference", dir.path().display(), if says { "claims" } else { "does not mention" });
                families += wired as usize;
            }
        }
        assert!(families >= 40, "{families} families with a wired echo reference");
    }
}
