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
    v
}

/// A device by its id or one of its other names, case ignored.
pub fn find(name: &str) -> Option<Device> {
    all().into_iter().find(|d| d.is_named(name))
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
            assert!(find(d.id()).is_some());
        }
        assert_eq!(find("CORE2").map(|d| d.id()), Some("core2-v1.3"));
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
                let wired = ids.filter_map(find).any(|d| (d.build)().audio_references().iter().any(|r| r.2 != 0));
                let says = readme.contains("wired in the model");
                assert_eq!(wired, says, "{}: the README {} a wired echo reference", dir.path().display(), if says { "claims" } else { "does not mention" });
                families += wired as usize;
            }
        }
        assert!(families >= 40, "{families} families with a wired echo reference");
    }
}
