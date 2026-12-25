//! What a device is, as data: which SoC it is built around, and what it looks like. The emulator
//! configures the SoC from the first, the web page draws the device from the second — neither
//! has code for any particular board.
//!
//! The description is written in TOML, one `device.toml` per family next to the family's code,
//! and compiled in with `include_str!`. Its tables are the JSON the page receives (`/api/device`,
//! the `hello` message): lengths in millimetres from the body's top left corner, rectangles as
//! `[x, y, width, height]`.
//!
//! ```toml
//! [family]                 # who makes it and where it is documented
//! vendor = "M5Stack"
//! name = "Core2"
//! docs = ["https://docs.m5stack.com/en/core/core2"]
//!
//! [common]                 # merged into every [[device]]: tables member by member, other values replaced
//! chip = { soc = "esp32", package = "ESP32-D0WDQ6-V3", flash_mb = 16, psram_mb = 8 }   # flash_id = "c84019", efuse_user_data = "0201" optional
//! [common.look]
//! width = 54.0
//! ...
//!
//! [[device]]
//! id = "core2-v1.3"
//! title = "M5Stack Core2 v1.3"
//! ...
//! ```
//!
//! A `wiring` table (in `[common]` and each `[[device]]`) says how the device is built: its
//! buses, parts and lines (`crate::data`, described in `docs/wiring.md`).
use serde::{Deserialize, Serialize};

/// A rectangle, `[x, y, width, height]` in millimetres. Keys and ports on a side stick out of
/// the body: their rectangle may lie outside it.
pub type Rect = [f32; 4];

/// The SoC and what is bonded or soldered to it.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ChipInfo {
    /// which SoC: `esp32`, `esp32s3`, `esp32c3`, `esp32c6` (the emulator builds the machine from it)
    pub soc: String,
    /// the chip's package as Espressif names it (`ESP32-D0WDQ6-V3`, `ESP32-PICO-D4`, `ESP32-S3R8`):
    /// the SoC's eFuses report it, and firmware reads them to tell boards apart
    pub package: String,
    /// the module the chip sits in, when it is one (`ESP32-S3-WROOM-1-N16R8`, `M5Stamp S3`)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub module: Option<String>,
    pub flash_mb: u32,
    #[serde(default)]
    pub psram_mb: u32,
    /// `quad` or `octal`: the PSRAM's line mode, where the package and module names do not
    /// tell it (`ChipInfo::psram_mode`)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub psram: Option<String>,
    /// `octal` where the flash is an octal (OPI) part the SoC's eFuses mark as such (an
    /// ESP32-S3-WROOM-2: `EFUSE_FLASH_TYPE`); quad when absent
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flash: Option<String>,
    /// the flash chip's JEDEC ID in hex (`c84019` for a GD25Q256), when the board says which part it
    /// carries: firmware picks its flash driver by it (above 16 MB, only some drivers address it)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flash_id: Option<String>,
    /// what the board's maker programmed into the eFuse user-data block (`BLOCK_USR_DATA`,
    /// eFuse block 3), bytes in hex from its first: firmware reads a hardware revision from it
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub efuse_user_data: Option<String>,
}

impl ChipInfo {
    /// The line mode of the PSRAM die: `psram` when the description gives it, else what the ESP32-S3
    /// part numbers say — the in-package and module PSRAM of an "R2" part is a 2 MB quad die,
    /// that of an "R8", "R8V" or "R16V" part an octal one (ESP32-S3 datasheet, "Series
    /// comparison"; ESP32-S3-WROOM-1 and -PICO-1 datasheets, "Ordering information"); `Any` when
    /// neither names it (the model then answers both drivers' probes).
    pub fn psram_mode(&self) -> Result<esp_periph::PsramMode, String> {
        use esp_periph::PsramMode;
        match self.psram.as_deref() {
            Some("quad") => return Ok(PsramMode::Quad),
            Some("octal") => return Ok(PsramMode::Octal),
            Some(other) => return Err(format!("chip.psram {other:?}: quad or octal")),
            None => {}
        }
        if self.psram_mb == 0 { return Ok(PsramMode::Any); }
        for name in std::iter::once(&self.package).chain(self.module.as_ref()) {
            let upper = name.to_ascii_uppercase();
            // the PSRAM code is the last "R<digits>[V]" of the part number (N8R2, FH4R2, R8V)
            let Some(at) = upper.rfind('R') else { continue };
            let code: String = upper[at + 1..].chars().take_while(|c| c.is_ascii_digit()).collect();
            if code.is_empty() || !upper.starts_with("ESP32-S3") { continue; }
            return Ok(match code.as_str() { "2" => PsramMode::Quad, _ => PsramMode::Octal });
        }
        Ok(PsramMode::Any)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum KeyKind {
    /// a mechanical key on the face or a side
    Push,
    /// a marked area of the touch panel: pressing it is a touch at `touch` (panel coordinates),
    /// or without `touch` a key the touch controller reports as such
    Touch,
    /// a knob or wheel on a rotary encoder (`Board::with_encoder` with the same id): turned, not
    /// pressed — the page sends the `encoder` command with the detents turned
    Encoder,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct KeyLook {
    pub id: String,
    pub label: String,
    pub kind: KeyKind,
    pub at: Rect,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub touch: Option<[u16; 2]>,
}

/// A light on the device: `source` names what lights it — an output of the board's state
/// (`"led"`), or an LED of a strip (`"strip:side:3"`).
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct LampLook {
    pub source: String,
    pub at: Rect,
    /// its colour when lit; empty for an LED whose colour the firmware sets
    #[serde(default)]
    pub color: String,
}

/// A connector on the body: drawn, named, and nothing else (what is plugged in is not modelled
/// by the look). `kind` is free text the page may style by: `grove`, `usb-c`, `microsd`,
/// `header`, `mbus`, `hy2.0`, `ir`, ...
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct PortLook {
    pub id: String,
    pub label: String,
    pub kind: String,
    pub at: Rect,
    /// the GPIOs it carries, as `[pin, signal]`
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pins: Vec<(u8, String)>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub color: String,
}

/// An opening or a feature of the enclosure: a microphone or speaker grille, a camera lens, a
/// light sensor window, a screw. `kind` is free text the page may style by.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct HoleLook {
    pub kind: String,
    pub at: Rect,
    /// `round` (the default) or `rect`
    #[serde(default = "round")]
    pub shape: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub label: String,
}
fn round() -> String { "round".into() }
fn rect() -> String { "rect".into() }
fn backlit() -> String { "backlit".into() }

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Look {
    /// the body, mm, its corner radius and colour
    pub width: f32,
    pub height: f32,
    pub corner: f32,
    pub color: String,
    /// the visible area of the display, and its size in pixels; `pixels = [0, 0]` for a device
    /// without a display (the page draws no glass)
    pub screen: Rect,
    pub pixels: [u32; 2],
    /// `rect` (the default) or `round`: the page masks a round glass to its circle
    #[serde(default = "rect")]
    pub screen_shape: String,
    /// the corner radius of a rectangular glass's visible area, mm: the page masks the corners
    #[serde(default)]
    pub screen_corner: f32,
    /// how the panel is mounted: its own picture (`pixels`, `touch` in its own axes) turned
    /// clockwise by 0, 90, 180 or 270 degrees to show in `screen`
    #[serde(default)]
    pub screen_rotation: u16,
    /// the dark cover glass around the screen, where it reaches beyond a narrow frame, and its
    /// corner radius (mm)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover: Option<Rect>,
    #[serde(default)]
    pub cover_corner: f32,
    /// `backlit` (the default), `emissive` (OLED), `led` (an LED matrix: emissive, each pixel drawn
    /// as a round LED), `reflective` (memory LCD) or `epaper`: whether the backlight dims the
    /// picture and whether it stays without power
    #[serde(default = "backlit")]
    pub screen_kind: String,
    /// a monochrome glass's colours of an unlit and a lit pixel, `[dark, light]`
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub palette: Option<[String; 2]>,
    /// the touch panel's size in its own coordinates, when there is one: it starts at the
    /// screen's top left corner at the same scale and may extend beyond it
    #[serde(default)]
    pub touch: Option<[u16; 2]>,
    #[serde(default)]
    pub keys: Vec<KeyLook>,
    #[serde(default)]
    pub lamps: Vec<LampLook>,
    #[serde(default)]
    pub ports: Vec<PortLook>,
    #[serde(default)]
    pub holes: Vec<HoleLook>,
    /// printed on the body
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub label_at: [f32; 2],
}

/// What a USB connector of the board is wired to, for the computer on its cable.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum UsbKind {
    /// a USB bridge chip on a UART of the SoC
    Bridge,
    /// the SoC's USB-Serial-JTAG (on the S3 the OTG core shares its pins)
    SerialJtag,
    /// the SoC's OTG core alone: no serial port but what the firmware makes
    Otg,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct UsbPort {
    /// the connector: its id among `look.ports` where the page draws it
    pub port: String,
    pub kind: UsbKind,
    /// the bridge chip's part number (`CH9102F`)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chip: Option<String>,
    /// the UART the bridge is on
    #[serde(default)]
    pub uart: usize,
    /// whether the bridge's DTR and RTS reach EN and the BOOT strap through the two transistors
    /// Espressif's boards have there: taken for granted where a board's documents do not deny it
    #[serde(default = "yes")]
    pub auto_reset: bool,
    /// the ids the computer sees, where they are not the chip's own (`UsbPort::ids`)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vid: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pid: Option<u16>,
    /// no source says it: a guess
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub assumed: bool,
}
fn yes() -> bool { true }

/// USB vendor and product id of the bridge chips as they leave the factory:
/// CP210x https://github.com/torvalds/linux/blob/v6.12/drivers/usb/serial/cp210x.c (`0x10C4, 0xEA60`),
/// CH340 https://github.com/torvalds/linux/blob/v6.12/drivers/usb/serial/ch341.c (`0x1a86, 0x7523`),
/// CH343 and CH9102 https://github.com/WCHSoftGroup/ch343ser_linux/blob/7621f0ebe2bff5366595496d86b7ce377bf2ab9a/driver/ch343.c (`ch343_ids`).
const BRIDGES: &[(&str, u16, u16)] = &[("CP21", 0x10c4, 0xea60), ("CH340", 0x1a86, 0x7523), ("CH343", 0x1a86, 0x55d3), ("CH9102", 0x1a86, 0x55d4)];
/// USB-Serial-JTAG's (https://github.com/espressif/esptool/blob/v5.0.2/esptool/loader.py, `USB_JTAG_SERIAL_PID`).
const USB_SERIAL_JTAG: (u16, u16) = (0x303a, 0x1001);

impl UsbPort {
    /// The vendor and product id the computer sees; `None` for a chip not known here, and for the OTG
    /// core, whose ids the firmware picks.
    pub fn ids(&self) -> Option<(u16, u16)> {
        if let (Some(v), Some(p)) = (self.vid, self.pid) { return Some((v, p)); }
        match self.kind {
            UsbKind::SerialJtag => Some(USB_SERIAL_JTAG),
            UsbKind::Otg => None,
            UsbKind::Bridge => { let chip = self.chip.as_ref()?.to_ascii_uppercase(); BRIDGES.iter().find(|b| chip.starts_with(b.0)).map(|b| (b.1, b.2)) }
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct DeviceInfo {
    /// the name on the command line and in the API
    pub id: String,
    /// other names the command line accepts
    #[serde(default)]
    pub aliases: Vec<String>,
    pub title: String,
    /// one line: what is on the board
    pub summary: String,
    pub chip: ChipInfo,
    pub look: Look,
    /// what the page offers controls for: "power", "battery", "imu", "rtc", "env", "light", "mag",
    /// "sd", "touch", "mic", "speaker", "leds", "wifi", "camera"
    #[serde(default)]
    pub parts: Vec<String>,
    /// display controller variants the board was built with, first = default
    #[serde(default)]
    pub panels: Vec<String>,
    /// pins brought out to the expansion connectors and free for what is plugged in: (GPIO, what it is called there)
    #[serde(default)]
    pub expansion: Vec<(u8, String)>,
    /// the USB connectors: what each plug reaches (`UsbPort`); absent, a guess by the SoC
    /// (`DeviceInfo::usb_ports`)
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub usb: Vec<UsbPort>,
    /// the chips on the board by their directory name in `crates/chips` (`axp192`, `ili9342c`),
    /// or by part number when there is no model of them: what `docs/catalog.md` lists
    #[serde(default)]
    pub components: Vec<String>,
    /// parts without a control interface, covered by what the SoC models (an I2S amplifier, a
    /// PDM microphone): listed in the catalog, never modelled as chips
    #[serde(default)]
    pub passive: Vec<String>,
    /// how the parts are wired, for a device built from data (`crate::data`): not part of the
    /// page's JSON (`m5emu --wiring` prints it)
    #[serde(default, skip_serializing)]
    pub wiring: Option<crate::data::WiringSpec>,
}

impl DeviceInfo {
    /// The description as the page gets it: `usb` with the guess where the device has none, and
    /// with every port's ids.
    pub fn to_json(&self) -> String {
        let mut d = self.clone();
        d.usb = self.usb_ports();
        for p in &mut d.usb { if let Some((vid, pid)) = p.ids() { (p.vid, p.pid) = (Some(vid), Some(pid)); } }
        serde_json::to_string(&d).expect("a device description serialises")
    }
    /// The board's USB connectors. Where the description does not say, a guess: the SoC's own
    /// USB-Serial-JTAG on the first connector called USB, and on an ESP32, which has none, a
    /// bridge on UART0 with the auto-reset circuit.
    pub fn usb_ports(&self) -> Vec<UsbPort> {
        if !self.usb.is_empty() { return self.usb.clone(); }
        let port = self.look.ports.iter().find(|p| matches!(p.kind.as_str(), "usb-c" | "micro-usb" | "usb-micro")).map_or("usb", |p| &p.id).to_string();
        let kind = if self.chip.soc == "esp32" { UsbKind::Bridge } else { UsbKind::SerialJtag };
        vec![UsbPort { port, kind, chip: None, uart: 0, auto_reset: true, vid: None, pid: None, assumed: true }]
    }
    pub fn has_part(&self, part: &str) -> bool { self.parts.iter().any(|p| p == part) }
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct FamilyInfo {
    pub vendor: String,
    pub name: String,
    #[serde(default)]
    pub docs: Vec<String>,
}

/// A family's `device.toml`: who makes it and its devices, each with `common` merged in.
#[derive(Clone, Debug)]
pub struct Family { pub family: FamilyInfo, pub devices: Vec<DeviceInfo> }

/// `over` laid onto `base`: tables member by member, everything else replaced. Within
/// `wiring`, a list of tables that all have an `id` is merged by id: an entry of `over` is laid
/// onto the entry of `base` with its id, or added at the end; `omit = true` removes it.
fn merge(base: &mut toml::Value, over: toml::Value) -> Result<(), String> { merge_in(base, over, false) }
fn merge_in(base: &mut toml::Value, over: toml::Value, wiring: bool) -> Result<(), String> {
    let by_id = |a: &toml::Value| a.as_array().is_some_and(|a| a.iter().all(|e| e.get("id").is_some_and(toml::Value::is_str)));
    match (base, over) {
        (toml::Value::Table(b), toml::Value::Table(o)) => {
            for (k, v) in o {
                // a device's line replaces the common line of its name whole
                if wiring && k == "lines" {
                    if let (Some(toml::Value::Table(lines)), toml::Value::Table(v)) = (b.get_mut(&k), &v) {
                        for (name, line) in v { lines.insert(name.clone(), line.clone()); }
                        continue;
                    }
                }
                let inner = wiring || k == "wiring";
                // without an id an entry would replace the common list instead of joining it
                if wiring && ["bus", "part", "key", "strip"].contains(&k.as_str()) {
                    let whole = |l: &toml::Value| !l.is_array() || by_id(l);
                    if !whole(&v) || b.get(&k).is_some_and(|b| !whole(b)) { return Err(format!("wiring.{k}: every entry needs its `id`")); }
                    // twice in one list, an entry would be laid onto the first of its id
                    for list in [Some(&v), b.get(&k)].into_iter().flatten().filter_map(toml::Value::as_array) {
                        let ids: Vec<&str> = list.iter().filter_map(|e| e.get("id")?.as_str()).collect();
                        if let Some(i) = (1..ids.len()).find(|&i| ids[..i].contains(&ids[i])) { return Err(format!("wiring.{k}: {:?} twice", ids[i])); }
                    }
                }
                match b.get_mut(&k) { Some(slot) => merge_in(slot, v, inner)?, None => { b.insert(k, v); } }
            }
        }
        (slot, v) if wiring && by_id(slot) && by_id(&v) => {
            let list = slot.as_array_mut().unwrap();
            for mut e in v.as_array().unwrap().iter().cloned() {
                let omitted = e.as_table_mut().and_then(|t| t.remove("omit"));
                let id = e.get("id").and_then(toml::Value::as_str).unwrap_or_default().to_string();
                let omit = match omitted { None => false, Some(toml::Value::Boolean(true)) => true, Some(o) => return Err(format!("{id:?}: omit = {o}: `omit` is `true` or left out")) };
                match list.iter().position(|x| x.get("id").and_then(toml::Value::as_str) == Some(id.as_str())) {
                    Some(i) if omit => { list.remove(i); }
                    Some(i) => merge_in(&mut list[i], e, true)?,
                    None if omit => return Err(format!("{id:?} is omitted, but `common` has no such entry")),
                    None => list.push(e),
                }
            }
        }
        (slot, v) => *slot = v,
    }
    Ok(())
}

impl Family {
    pub fn parse(text: &str) -> Result<Family, String> {
        let mut doc: toml::Table = toml::from_str(text).map_err(|e| e.to_string())?;
        let family: FamilyInfo = match doc.remove("family") { Some(v) => v.try_into().map_err(|e: toml::de::Error| format!("[family]: {e}"))?, None => FamilyInfo::default() };
        let common = doc.remove("common").unwrap_or_else(|| toml::Value::Table(Default::default()));
        let entries = match doc.remove("device") { Some(toml::Value::Array(a)) => a, _ => return Err("no [[device]] entries".into()) };
        if let Some(k) = doc.keys().next() { return Err(format!("unknown table {k:?}")); }
        let mut devices = Vec::new();
        for (n, entry) in entries.into_iter().enumerate() {
            let mut v = common.clone();
            let name = entry.get("id").and_then(toml::Value::as_str).map_or_else(|| format!("device {}", n + 1), |id| format!("device {id:?}"));
            merge(&mut v, entry).map_err(|e| format!("{name}: {e}"))?;
            let d: DeviceInfo = v.try_into().map_err(|e: toml::de::Error| format!("{name}: {}", e.to_string().trim_end()))?;
            crate::data::check::device(&d).map_err(|e| format!("{name}: {e}"))?;
            if devices.iter().any(|x: &DeviceInfo| x.id == d.id) { return Err(format!("{name} twice")); }
            devices.push(d);
        }
        Ok(Family { family, devices })
    }
    /// The device `id`; a missing one is a mistake in the family's code, caught by its tests.
    pub fn device(&'static self, id: &str) -> &'static DeviceInfo {
        self.devices.iter().find(|d| d.id == id).unwrap_or_else(|| panic!("device.toml of {} has no device {id:?}", self.family.name))
    }
}

/// An entry of the emulator's device list: its description and how to build one.
pub struct Device {
    pub info: &'static DeviceInfo,
    pub build: Box<dyn Fn() -> crate::Board + Send + Sync>,
}
impl Device {
    pub fn id(&self) -> &'static str { &self.info.id }
    /// `name` is its id or one of its aliases, case ignored.
    pub fn is_named(&self, name: &str) -> bool { self.info.id.eq_ignore_ascii_case(name) || self.info.aliases.iter().any(|a| a.eq_ignore_ascii_case(name)) }
}

/// For a family's tests: every device of its `device.toml` is built by its code, and every
/// device it builds describes itself as the one it is listed as.
pub fn check_family(family: &'static Family, devices: &[Device]) {
    for d in &family.devices {
        assert!(devices.iter().any(|dev| dev.info.id == d.id), "{} of device.toml is not built by the family's code", d.id);
    }
    for dev in devices {
        let b = (dev.build)();
        assert_eq!(b.info.id, dev.info.id, "built as {} but listed as {}", b.info.id, dev.info.id);
        assert!(serde_json::from_str::<serde_json::Value>(&b.info.to_json()).is_ok());
    }
}

#[cfg(test)]
mod tests {
    use super::ChipInfo;
    use esp_periph::PsramMode;

    fn chip(package: &str, module: Option<&str>, psram: Option<&str>) -> ChipInfo {
        ChipInfo { soc: "esp32s3".into(), package: package.into(), module: module.map(Into::into), flash_mb: 8, psram_mb: 2, psram: psram.map(Into::into), flash: None, flash_id: None, efuse_user_data: None }
    }

    #[test]
    fn the_psram_line_mode_comes_from_the_part_number_unless_given() {
        assert_eq!(chip("ESP32-S3FH4R2", None, None).psram_mode(), Ok(PsramMode::Quad));
        assert_eq!(chip("ESP32-S3R8", None, None).psram_mode(), Ok(PsramMode::Octal));
        assert_eq!(chip("ESP32-S3R8V", None, None).psram_mode(), Ok(PsramMode::Octal));
        assert_eq!(chip("ESP32-S3", Some("ESP32-S3-WROOM-1-N8R2"), None).psram_mode(), Ok(PsramMode::Quad));
        assert_eq!(chip("ESP32-S3", Some("ESP32-S3-PICO-1-N8R8"), None).psram_mode(), Ok(PsramMode::Octal));
        assert_eq!(chip("ESP32-S3", Some("ESP32-S3-WROOM-1"), None).psram_mode(), Ok(PsramMode::Any));
        assert_eq!(chip("ESP32-S3R8", None, Some("quad")).psram_mode(), Ok(PsramMode::Quad));
        assert!(chip("ESP32-S3", None, Some("hex")).psram_mode().is_err());
    }
}
