//! What a device is, as data: which chip it is built around, and what it looks like. The
//! emulator configures the SoC from the first, the web page draws the device from the second —
//! neither has code for any particular board.

/// The ESP32 package and what is bonded to it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Package { D0wdq6, PicoD4, PicoV302 }
impl Package {
    /// EFUSE_RD_CHIP_VER_PKG
    pub fn efuse_code(self) -> u32 { match self { Package::D0wdq6 => 0, Package::PicoD4 => 5, Package::PicoV302 => 6 } }
    pub fn name(self) -> &'static str { match self { Package::D0wdq6 => "ESP32-D0WDQ6-V3", Package::PicoD4 => "ESP32-PICO-D4", Package::PicoV302 => "ESP32-PICO-V3-02" } }
}

#[derive(Clone, Copy, Debug)]
pub struct ChipInfo { pub package: Package, pub flash_mb: u32, pub psram_mb: u32 }

/// A rectangle on the face of the device, in millimetres from its top left corner. Keys on a
/// side stick out of the body: their rectangle may lie outside it.
#[derive(Clone, Copy, Debug)]
pub struct Rect { pub x: f32, pub y: f32, pub w: f32, pub h: f32 }
pub const fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect { Rect { x, y, w, h } }

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum KeyKind {
    /// a mechanical key on the face or a side
    Push,
    /// a marked area of the touch panel: pressing it is a touch at `touch` (panel coordinates)
    Touch,
}
#[derive(Clone, Debug)]
pub struct KeyLook { pub id: &'static str, pub label: &'static str, pub kind: KeyKind, pub at: Rect, pub touch: Option<(u16, u16)> }

/// A light on the device: `source` names what lights it — an output of the board's state
/// (`"led"`), or an LED of a strip (`"strip:side:3"`).
#[derive(Clone, Debug)]
pub struct LampLook { pub source: String, pub at: Rect, pub color: &'static str }

#[derive(Clone, Debug)]
pub struct Look {
    /// the body, mm, its corner radius and colour
    pub width: f32, pub height: f32, pub corner: f32, pub color: &'static str,
    /// the visible area of the display, and its size in pixels
    pub screen: Rect, pub pixels: (u32, u32),
    /// the touch panel's size in its own coordinates, when there is one: it starts at the
    /// screen's top left corner at the same scale and may extend beyond it
    pub touch: Option<(u16, u16)>,
    pub keys: Vec<KeyLook>,
    pub lamps: Vec<LampLook>,
    /// printed on the body
    pub label: &'static str, pub label_at: (f32, f32),
}

#[derive(Clone, Debug)]
pub struct DeviceInfo {
    /// the name on the command line and in the API
    pub id: &'static str,
    pub title: &'static str,
    /// one line: what is on the board
    pub summary: &'static str,
    pub chip: ChipInfo,
    pub look: Look,
    /// what the page offers controls for: "power", "battery", "imu", "rtc", "sd", "touch", "mic", "speaker", "leds"
    pub parts: Vec<&'static str>,
    /// display controller variants the board was built with, first = default
    pub panels: Vec<&'static str>,
    /// pins brought out to the expansion connectors and free for what is plugged in: (GPIO, what it is called there)
    pub expansion: Vec<(u8, &'static str)>,
}

fn js(s: &str) -> String { format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\"")) }
fn rect_json(r: &Rect) -> String { format!("[{},{},{},{}]", r.x, r.y, r.w, r.h) }

impl DeviceInfo {
    pub fn to_json(&self) -> String {
        let l = &self.look;
        let keys: Vec<String> = l.keys.iter().map(|k| format!("{{\"id\":{},\"label\":{},\"kind\":{},\"at\":{}{}}}", js(k.id), js(k.label),
            js(if k.kind == KeyKind::Touch { "touch" } else { "push" }), rect_json(&k.at), k.touch.map_or(String::new(), |(x, y)| format!(",\"touch\":[{x},{y}]")))).collect();
        let lamps: Vec<String> = l.lamps.iter().map(|m| format!("{{\"source\":{},\"at\":{},\"color\":{}}}", js(&m.source), rect_json(&m.at), js(m.color))).collect();
        let list = |v: &[&'static str]| v.iter().map(|s| js(s)).collect::<Vec<_>>().join(",");
        format!(concat!("{{\"id\":{},\"title\":{},\"summary\":{},\"chip\":{{\"package\":{},\"flash_mb\":{},\"psram_mb\":{}}},",
                        "\"look\":{{\"width\":{},\"height\":{},\"corner\":{},\"color\":{},\"screen\":{},\"pixels\":[{},{}],\"touch\":{},\"keys\":[{}],\"lamps\":[{}],\"label\":{},\"label_at\":[{},{}]}},",
                        "\"parts\":[{}],\"panels\":[{}],\"expansion\":[{}]}}"),
                js(self.id), js(self.title), js(self.summary), js(self.chip.package.name()), self.chip.flash_mb, self.chip.psram_mb,
                l.width, l.height, l.corner, js(l.color), rect_json(&l.screen), l.pixels.0, l.pixels.1,
                l.touch.map_or("null".to_string(), |(w, h)| format!("[{w},{h}]")), keys.join(","), lamps.join(","), js(l.label), l.label_at.0, l.label_at.1,
                list(&self.parts), list(&self.panels), self.expansion.iter().map(|(pin, name)| format!("[{pin},{}]", js(name))).collect::<Vec<_>>().join(","))
    }
}

/// An entry of the emulator's device list: how to build one.
pub struct Device {
    pub id: &'static str,
    /// other names the command line accepts
    pub aliases: &'static [&'static str],
    pub title: &'static str,
    pub summary: &'static str,
    pub build: fn() -> crate::Board,
}
