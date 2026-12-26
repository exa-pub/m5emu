//! What the schema's types cannot refuse: ids that name nothing or two things, pins no SoC has,
//! two parts one address or select reaches, a member a part does not follow (a `reset` on a
//! sensor, a `variant` of a chip that has none). Each would build a board that quietly is not
//! the one described, so each is an error that names the table, its id and the member.
use super::{registry, BusSpec, KeySpec, Line, LineSpec, PartSpec, WiringSpec};
use std::collections::BTreeSet;

type Check = Result<(), String>;

/// The SoCs a device can be built around and how many GPIOs each has (the technical reference manuals' GPIO chapters;
/// `SOC_GPIO_PIN_COUNT` of ESP-IDF's `soc_caps.h`).
const SOCS: &[(&str, u8)] = &[("esp32", 40), ("esp32s3", 49), ("esp32c3", 22), ("esp32c6", 31), ("esp32c5", 29), ("esp32p4", 55), ("esp32s31", 62)];
fn chip_pins(soc: &str) -> u8 { SOCS.iter().find(|s| s.0 == soc).map_or(0, |s| s.1) }

fn unique<'a>(what: &str, ids: impl Iterator<Item = &'a str>) -> Check {
    let mut seen = BTreeSet::new();
    for id in ids {
        if id.is_empty() { return Err(format!("a {what} with an empty id")); }
        if !seen.insert(id) { return Err(format!("{what} {id:?} twice")); }
    }
    Ok(())
}

/// The members of a bus its kind has.
fn bus_members(kind: &str) -> Option<&'static [&'static str]> {
    Some(match kind {
        "i2c" => &["sda", "scl"],
        "spi" => &["sclk", "mosi", "miso", "lines"],
        "i2s" => &["mclk", "bclk", "ws", "dout", "din"],
        "uart" => &["tx", "rx"],
        "sdmmc" => &["clk", "cmd", "data"],
        "i80" => &["wr", "data"],
        "hub75" => &["data"],
        "dvp" => &["xclk", "pclk", "vsync", "href", "data"],
        "csi" => &["xclk"],
        "rgb" | "dsi" => &[],
        _ => return None,
    })
}

fn bus(b: &BusSpec) -> Check {
    let has = bus_members(&b.kind).ok_or_else(|| format!("bus {}: unknown kind {:?}", b.id, b.kind))?;
    let mut given: Vec<&str> = b.pins().into_iter().map(|p| p.0).filter(|n| b.named(n).is_some()).collect();
    if !b.data.is_empty() { given.push("data"); }
    if !b.lines.is_empty() { given.push("lines"); }
    if let Some(m) = given.iter().find(|m| !has.contains(m)) { return Err(format!("bus {}: a bus of kind {} has no `{m}`", b.id, b.kind)); }
    let lines = match b.kind.as_str() { "sdmmc" => Some((1, 4)), "i80" | "dvp" => Some((8, 8)), "hub75" => Some((14, 14)), _ => None };
    if let Some((min, max)) = lines {
        if !(min..=max).contains(&b.data.len()) { return Err(format!("bus {}: {} data lines, a bus of kind {} has {max}", b.id, b.data.len(), b.kind)); }
    }
    for (name, _) in &b.lines { if b.named(name).is_some() { return Err(format!("bus {}: `{name}` is a pin and a line", b.id)); } }
    Ok(())
}

/// The buses, and that every part's are there: before the parts are made, which its bus decides.
pub(super) fn buses(spec: &WiringSpec) -> Check {
    unique("bus", spec.bus.iter().map(|b| b.id.as_str()))?;
    for b in &spec.bus { bus(b)?; }
    for p in &spec.part {
        let kind_of = |id: &str| spec.bus.iter().find(|b| b.id == id).map(|b| b.kind.as_str());
        for (member, id, kinds) in [("bus", &p.bus, None), ("spi", &p.spi, Some("spi")), ("i2s", &p.i2s, Some("i2s")), ("dvp", &p.dvp, Some("dvp"))] {
            let Some(id) = id else { continue };
            match (kind_of(id), kinds) {
                (None, _) => return Err(format!("part {}: {member} {id:?}: no such bus", p.id)),
                (Some(k), Some(want)) if k != want => return Err(format!("part {}: {member} {id:?} is {k}, not {want}", p.id)),
                _ => {}
            }
        }
    }
    Ok(())
}

/// What a part is to the board, which says the members it follows.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct Role {
    pub modelled: bool, pub hook: bool, pub display: bool, pub touch: bool, pub camera: bool, pub card: bool, pub uart: bool,
    pub i2c: bool, pub spi: bool, pub enable: bool, pub monitor: bool, pub leds: bool, pub power: bool, pub audio: bool, pub inputs: bool,
}

/// The members of a part that its role does not follow.
fn unfollowed(p: &PartSpec, r: &Role) -> Option<(&'static str, &'static str)> {
    let audio = p.din.is_some() || p.dout.is_some();
    let stage = p.after.is_some();
    let chip = p.chip.as_str();
    let listed = !r.modelled && !r.hook;      // without a model: listed for its pins and lines
    let checks: [(bool, bool, &str, &str); 36] = [
        (p.address.is_some(), r.i2c || listed, "address", "is no I2C chip"),
        (!p.addresses.is_empty(), matches!(chip, "gt911" | "gt1151"), "addresses", "answers at one address"),
        (p.latched.is_some(), matches!(chip, "gt911" | "gt1151"), "latched", "latches no address"),
        (p.cs.is_some(), r.spi || r.card || r.display || listed, "cs", "has no select"),
        (p.dc.is_some(), r.display, "dc", "is no display"),
        (p.busy.is_some(), r.display || r.spi, "busy", "has no BUSY output the board follows"),
        (p.te.is_some(), r.display, "te", "is no display"),
        (p.int.is_some(), r.touch || listed, "int", "is no touch panel (the interrupt of another chip is an `input` from its `int`)"),
        (p.int_from.is_some(), r.touch, "int_from", "is no touch panel"),
        (p.loopback.is_some(), p.din.is_some() && p.dout.is_some(), "loopback", "does not both play and record"),
        (!p.chip_inputs.is_empty(), r.hook || r.inputs, "chip_inputs", "has no inputs of its own"),
        (p.reset.is_some(), r.display || r.touch || r.camera || audio || stage || listed, "reset", "has no reset the board follows"),
        (p.supply.is_some(), r.display || r.card || r.uart || r.i2c || audio || stage || listed, "supply", "has no supply the board follows"),
        (p.analog_supply.is_some(), audio, "analog_supply", "neither plays nor records"),
        (p.enable.is_some(), r.enable || listed, "enable", "has no enable input"),
        (p.backlight.is_some(), r.display, "backlight", "is no display"),
        (p.pwdn.is_some(), r.camera || listed, "pwdn", "is no camera"),
        (p.dvp.is_some(), r.camera || listed, "dvp", "is no camera"),
        (p.i2s.is_some(), audio, "i2s", "has neither `din` nor `dout`"),
        (audio, r.audio || r.hook || listed, "din` or `dout", "neither plays nor records"),
        (p.echo_of.is_some(), p.din.is_some(), "echo_of", "has no `din`"),
        (p.panel.is_some() || p.glass.is_some(), r.display, "panel` or `glass", "is no display"),
        (p.size.is_some() || p.mount.is_some(), r.touch, "size` or `mount", "is no touch panel"),
        (p.megabytes.is_some(), r.card, "megabytes", "is no card socket"),
        (p.variant.is_some(), registry::takes(chip, "variant"), "variant", "has one variant"),
        (p.channel.is_some(), registry::takes(chip, "channel"), "channel", "has no channel select"),
        (p.cell_mah.is_some(), registry::takes(chip, "cell_mah"), "cell_mah", "takes no cell"),
        (!p.otp.is_empty(), registry::takes(chip, "otp"), "otp", "takes no factory programming"),
        (!p.key_points.is_empty(), registry::takes(chip, "key_points"), "key_points", "takes no key points"),
        (p.factory_size.is_some(), registry::takes(chip, "factory_size"), "factory_size", "takes no factory size"),
        (p.calibration.is_some(), registry::takes(chip, "calibration"), "calibration", "takes no calibration"),
        (!p.version.is_empty(), registry::takes(chip, "version"), "version", "takes no version"),
        (p.leds.is_some(), registry::takes(chip, "leds"), "leds", "takes no LED count"),
        (p.strip.is_some(), r.leds, "strip", "drives no LEDs"),
        (p.power_chip.is_some(), r.power, "power_chip", "has no power model"),
        (p.shunt_mohm.is_some() || !p.measures.is_empty(), r.monitor, "measures` or `shunt_mohm", "measures nothing"),
    ];
    checks.iter().find(|c| c.0 && !c.1).map(|c| (c.2, c.3))
}

fn part(spec: &WiringSpec, p: &PartSpec, r: &Role) -> Check {
    if !p.chip.is_empty() && p.hook.is_some() { return Err(format!("part {}: `chip` and `hook` exclude each other", p.id)); }
    for (member, id) in [("after", &p.after), ("echo_of", &p.echo_of), ("behind", &p.behind)] {
        if let Some(id) = id { if (*id == p.id && member != "echo_of") || !spec.part.iter().any(|q| q.id == *id) { return Err(format!("part {}: {member} {id:?}: no such part", p.id)); } }
    }
    if r.display && !registry::DISPLAYS.contains(&p.chip.as_str()) { return Err(format!("part {}: chip {:?} is no display controller (`crates/chips/src/display`)", p.id, p.chip)); }
    if let Some((member, why)) = unfollowed(p, r) { return Err(format!("part {}: `{member}`: {} {why}", p.id, if p.chip.is_empty() { "it" } else { &p.chip })); }
    if let Some(a) = p.address.into_iter().chain(p.addresses.iter().copied()).find(|a| !(0x08..0x78).contains(a)) {
        return Err(format!("part {}: address {a:#04x}: 7-bit I2C addresses are 0x08 to 0x77", p.id));
    }
    if p.latched.is_some_and(|a| !p.addresses.contains(&a)) { return Err(format!("part {}: `latched` is none of its `addresses`", p.id)); }
    if p.after.is_some() && r.enable && p.enable.is_none() {
        return Err(format!("part {}: {} is off until something drives its enable: `enable` a line, or \"high\" where the board holds it on", p.id, p.chip));
    }
    if p.echo_of.is_some() != !p.echo_inputs.is_empty() { return Err(format!("part {}: `echo_of` and `echo_inputs` go together", p.id)); }
    if p.echo_series.is_some() && p.echo_of.is_none() { return Err(format!("part {}: `echo_series` without `echo_of`", p.id)); }
    if p.echo_shunt.is_some_and(|r| r == 0 || p.echo_series.is_none()) { return Err(format!("part {}: `echo_shunt`: ohms, with `echo_series`", p.id)); }
    if p.turns.is_some_and(|t| t > 3 || !r.display) { return Err(format!("part {}: `turns`: a display's quarter turns, 0 to 3", p.id)); }
    Ok(())
}

/// The numbers of a part, before anything is made of them.
pub(super) fn numbers(p: &PartSpec) -> Check {
    if p.size.is_some_and(|[w, h]| w == 0 || h == 0) { return Err(format!("part {}: `size` is empty", p.id)); }
    if p.megabytes.is_some_and(|m| m != 0 && !(8..=2000).contains(&m)) { return Err(format!("part {}: `megabytes`: 0 (no card) or 8 to 2000", p.id)); }
    if p.cell_mah.is_some_and(|m| !(m > 0.0 && m <= 1e6)) { return Err(format!("part {}: `cell_mah` {} is no capacity", p.id, p.cell_mah.unwrap_or(0.0))); }
    if p.shunt_mohm.is_some_and(|m| !(m > 0.0 && m <= 1e6)) { return Err(format!("part {}: `shunt_mohm` is no resistance", p.id)); }
    if p.leds.is_some_and(|n| n == 0 || n > 4096) { return Err(format!("part {}: `leds`: 1 to 4096", p.id)); }
    if let Some(g) = &p.glass {
        let sides = [("width", g.width, 1), ("height", g.height, 1), ("x", g.x, 0), ("y", g.y, 0), ("mem_width", g.mem_width.unwrap_or(1), 1), ("mem_height", g.mem_height.unwrap_or(1), 1)];
        if let Some((n, v, _)) = sides.iter().find(|(_, v, min)| !(*min..=4096).contains(v)) { return Err(format!("part {}: glass `{n}` {v}: up to 4096", p.id)); }
    }
    if let Some(m) = &p.matrix {
        let sizes = [m.panel[0], m.panel[1], m.glass[0], m.glass[1]];
        if sizes.iter().any(|n| !(1..=1024).contains(n)) || m.places.iter().any(|[x, y]| x + m.panel[0] > m.glass[0] || y + m.panel[1] > m.glass[1]) {
            return Err(format!("part {}: `matrix`: a panel does not lie on the glass", p.id));
        }
    }
    Ok(())
}

/// Two parts one transaction would reach.
fn shared_selects(spec: &WiringSpec, roles: &[Role]) -> Check {
    let key = |l: &Line| format!("{l:?}");
    for b in &spec.bus {
        let on: Vec<(&PartSpec, &Role)> = spec.part.iter().zip(roles).filter(|(p, r)| r.modelled && (p.bus.as_ref() == Some(&b.id) || p.spi.as_ref() == Some(&b.id))).collect();
        for (i, (p, r)) in on.iter().enumerate() {
            for (q, _) in &on[i + 1..] {
                match b.kind.as_str() {
                    "i2c" => {
                        let of = |p: &PartSpec| p.address.into_iter().chain(p.addresses.iter().copied()).collect::<Vec<u8>>();
                        if let Some(a) = of(p).into_iter().find(|a| of(q).contains(a)) { return Err(format!("parts {} and {}: both at address {a:#04x} on bus {}", p.id, q.id, b.id)); }
                    }
                    "spi" | "i80" => match (&p.cs, &q.cs) {
                        (Some(a), Some(c)) if key(a) == key(c) => return Err(format!("parts {} and {}: one `cs` on bus {}", p.id, q.id, b.id)),
                        // a slave whose select is tied low hears everything on its bus
                        (None, _) | (_, None) => return Err(format!("parts {} and {} on bus {}: `cs` is missing on one of them", p.id, q.id, b.id)),
                        _ => {}
                    },
                    "rgb" | "dsi" | "hub75" | "sdmmc" | "uart" if r.modelled => return Err(format!("parts {} and {}: one bus of kind {} carries one part", p.id, q.id, b.kind)),
                    _ => {}
                }
            }
        }
    }
    Ok(())
}

fn key(k: &KeySpec) -> Check {
    let ways = [("expander", k.expander.is_some()), ("ladder", k.ladder.is_some()), ("touch_key", k.touch_key.is_some()), ("encoder", k.encoder.is_some()), ("hook", k.hook.is_some()),
                ("keypad", k.keypad.is_some()), ("latch", k.latch), ("toggle", k.toggle)];
    let given: Vec<&str> = ways.iter().filter(|w| w.1).map(|w| w.0).collect();
    if given.len() > 1 { return Err(format!("key {}: `{}` and `{}` exclude each other", k.id, given[0], given[1])); }
    let way = given.first().copied().unwrap_or("pin");
    let extra = [("pin", k.pin.is_some(), &["pin", "toggle"][..]), ("active", k.active.is_some(), &["pin"]), ("input", k.input.is_some(), &["expander"]), ("volts", k.volts.is_some(), &["ladder"]), ("cell", k.cell.is_some(), &["keypad"])];
    if let Some(e) = extra.iter().find(|e| e.1 && !e.2.contains(&way)) { return Err(format!("key {}: `{}` does not go with `{way}`", k.id, e.0)); }
    Ok(())
}

/// Every line of the wiring, with where it stands, to `f`.
fn lines<'a>(spec: &'a WiringSpec, f: &mut dyn FnMut(&str, &'a Line) -> Check) -> Check {
    fn walk<'a>(at: &str, l: &'a Line, f: &mut dyn FnMut(&str, &'a Line) -> Check) -> Check {
        f(at, l)?;
        if let Line::Spec(s) = l { for l in s.all.iter().chain(&s.any).chain(s.gate.as_deref()) { walk(at, l, f)?; } }
        Ok(())
    }
    for (n, l) in &spec.lines { walk(&format!("line {n}"), l, f)?; }
    for b in &spec.bus { for (n, l) in &b.lines { walk(&format!("bus {} {n}", b.id), l, f)?; } }
    for p in &spec.part {
        for (n, l) in [("cs", &p.cs), ("int_from", &p.int_from), ("reset", &p.reset), ("supply", &p.supply), ("analog_supply", &p.analog_supply), ("enable", &p.enable), ("backlight", &p.backlight), ("pwdn", &p.pwdn)] {
            if let Some(l) = l { walk(&format!("part {} {n}", p.id), l, f)?; }
        }
        for (n, l) in &p.chip_inputs { walk(&format!("part {} {n}", p.id), l, f)?; }
    }
    for i in &spec.input { walk(&format!("input to {}", i.to), &i.from, f)?; }
    for a in &spec.analog { walk(&format!("analog pin {}", a.pin), &a.from, f)?; }
    if let Some(c) = &spec.coprocessor { walk("coprocessor enable", &c.enable, f)?; }
    Ok(())
}

/// The named lines `l` refers to.
fn names<'a>(l: &'a Line, spec: &WiringSpec, out: &mut Vec<&'a str>) {
    let mut add = |s: &'a str| if spec.lines.contains_key(s) { out.push(s) };
    match l {
        Line::Pin(_) => {}
        Line::Name(s) => add(s),
        Line::Spec(s) => { if let Some(f) = &s.from { add(f); } for l in s.all.iter().chain(&s.any).chain(s.gate.as_deref()) { names(l, spec, out); } }
    }
}

/// A named line that reads itself, by way of the others it names.
fn cycle(spec: &WiringSpec) -> Check {
    fn visit<'a>(n: &'a str, spec: &'a WiringSpec, path: &mut Vec<&'a str>, done: &mut BTreeSet<&'a str>) -> Check {
        if done.contains(n) { return Ok(()); }
        if let Some(i) = path.iter().position(|p| *p == n) { return Err(format!("line {n}: it reads itself: {} -> {n}", path[i..].join(" -> "))); }
        path.push(n);
        let mut next = Vec::new();
        if let Some(l) = spec.lines.get(n) { names(l, spec, &mut next); }
        for m in next { visit(m, spec, path, done)?; }
        path.pop();
        done.insert(n);
        Ok(())
    }
    let mut done = BTreeSet::new();
    for n in spec.lines.keys() { visit(n, spec, &mut Vec::new(), &mut done)?; }
    Ok(())
}

fn line_table(at: &str, s: &LineSpec) -> Check {
    if !s.all.is_empty() && !s.any.is_empty() { return Err(format!("{at}: a line has `all` or `any`, not both")); }
    if s.from.is_none() { if let Some(m) = [("pull", s.pull.is_some()), ("min_mv", s.min_mv.is_some()), ("curve", s.curve.is_some())].iter().find(|m| m.1) { return Err(format!("{at}: `{}` needs `from`", m.0)); } }
    if let Some(c) = &s.curve {
        super::wiring::Curve::parse(c).map_err(|e| format!("{at}: {e}"))?;
        let of = match c.name.as_str() { "knee" => ["from_mv", "to_mv", "floor"].as_slice(), _ => &["full_mv", "min"] };
        let given = [("from_mv", c.from_mv), ("to_mv", c.to_mv), ("floor", c.floor), ("full_mv", c.full_mv), ("min", c.min)];
        if let Some(g) = given.iter().find(|g| g.1.is_some() && !of.contains(&g.0)) { return Err(format!("{at}: curve {} has no `{}`", c.name, g.0)); }
        if given.iter().any(|g| g.1.is_some_and(|v| !(0.0..=100_000.0).contains(&v))) || [c.floor, c.min].iter().flatten().any(|&v| v > 1.0) { return Err(format!("{at}: curve {}: a number out of its range", c.name)); }
        if c.name == "knee" && c.from_mv >= c.to_mv { return Err(format!("{at}: curve knee: `from_mv` is not below `to_mv`")); }
        if c.full_mv == Some(0.0) { return Err(format!("{at}: curve {}: `full_mv` is 0", c.name)); }
    }
    Ok(())
}

/// The pins the wiring gives a use, each with where; `NC` (255) lines of a bus left out.
fn pins<'a>(spec: &'a WiringSpec, f: &mut dyn FnMut(&str, u8) -> Check) -> Check {
    for b in &spec.bus { for (n, p) in b.pins() { f(&format!("bus {} {n}", b.id), p)?; } }
    for p in &spec.part {
        for (n, v) in [("dc", p.dc), ("busy", p.busy), ("te", p.te), ("int", p.int), ("din", p.din), ("dout", p.dout)] { if let Some(v) = v { f(&format!("part {} {n}", p.id), v)?; } }
        for l in &p.uart_lines { f(&format!("part {} uart line {}", p.id, l.name), l.pin)?; }
    }
    for k in &spec.key { for v in k.pin.into_iter().chain(k.ladder).chain(k.encoder.into_iter().flatten()) { f(&format!("key {}", k.id), v)?; } }
    for l in &spec.ladder { f("ladder", l.pin)?; }
    for s in &spec.strip { f(&format!("strip {}", s.id), s.pin)?; }
    for p in &spec.pull { f("pull", p.pin)?; }
    for p in spec.wire.iter().flatten() { f("wire", *p)?; }
    if let Some(b) = &spec.battery { f("battery", b.pin)?; }
    for a in &spec.analog { f("analog", a.pin)?; }
    if let Some(p) = spec.speaker { f("speaker", p)?; }
    lines(spec, &mut |at, l| {
        let named = |s: &str| s.strip_prefix("gpio").and_then(|n| n.parse::<u8>().ok());
        let pin = match l { Line::Pin(p) => Some(*p), Line::Name(s) if !spec.lines.contains_key(s) => named(s), Line::Spec(s) => s.from.as_deref().filter(|s| !spec.lines.contains_key(*s)).and_then(named), _ => None };
        pin.map_or(Ok(()), |p| f(at, p))
    })?;
    for i in &spec.input { if let Some(p) = i.to.strip_prefix("gpio").and_then(|n| n.parse().ok()) { f(&format!("input to {}", i.to), p)?; } }
    Ok(())
}

/// The wiring of a board on `soc`, `roles` saying what each part is.
pub(super) fn wiring(spec: &WiringSpec, soc: &str, roles: &[Role]) -> Check {
    unique("part", spec.part.iter().map(|p| p.id.as_str()))?;
    unique("key", spec.key.iter().map(|k| k.id.as_str()))?;
    unique("strip", spec.strip.iter().map(|s| s.id.as_str()).chain(spec.part.iter().filter_map(|p| p.strip.as_deref())))?;
    unique("output", spec.outputs.iter().map(String::as_str))?;
    unique("input to", spec.input.iter().map(|i| i.to.as_str()))?;
    for (p, r) in spec.part.iter().zip(roles) { part(spec, p, r)?; }
    shared_selects(spec, roles)?;
    for k in &spec.key { key(k)?; }
    for (i, w) in spec.wire.iter().enumerate() {
        if w.len() < 2 { return Err(format!("wire {w:?}: from a pin to another")); }
        if let Some(p) = w.iter().find(|p| w.iter().filter(|q| q == p).count() > 1 || spec.wire[..i].iter().flatten().any(|q| q == *p)) { return Err(format!("wire {w:?}: pin {p} twice")); }
    }
    for (i, l) in spec.ladder.iter().enumerate() { if spec.ladder[..i].iter().any(|m| m.pin == l.pin) { return Err(format!("ladder: pin {} twice", l.pin)); } }
    for k in &spec.key { if let Some(p) = k.ladder { if !spec.ladder.iter().any(|l| l.pin == p) { return Err(format!("key {}: no `ladder` on pin {p} (there is {:?})", k.id, spec.ladder.iter().map(|l| l.pin).collect::<Vec<_>>())); } } }
    for (i, e) in spec.expander_line.iter().enumerate() { if spec.expander_line[..i].iter().any(|f| f.line == e.line) { return Err(format!("expander_line {} twice", e.line)); } }
    for s in &spec.strip { if s.leds == 0 || s.leds > 4096 { return Err(format!("strip {}: `leds`: 1 to 4096", s.id)); } }
    if let Some(c) = &spec.coprocessor {
        if chip_pins(&c.soc) == 0 || c.sdio_slot > 1 || !(1..=128).contains(&c.flash_mb) { return Err(format!("coprocessor: `soc` {:?}, `sdio_slot` {}, `flash_mb` {}: a SoC, 0 or 1, 1 to 128", c.soc, c.sdio_slot, c.flash_mb)); }
    }
    if let Some(b) = &spec.battery { if !(b.ratio > 0.0 && b.ratio <= 1.0) { return Err("battery: `ratio` is the pad's share of the cell's voltage, above 0 and at most 1".into()); } }

    cycle(spec)?;
    lines(spec, &mut |at, l| match l { Line::Spec(s) => line_table(at, s), _ => Ok(()) })?;
    let count = chip_pins(soc);
    pins(spec, &mut |at, p| {
        // a number from 64 up is a bus line something else drives, which must say so
        if p < count || spec.expander_line.iter().any(|e| e.line == p) { Ok(()) } else { Err(format!("{at}: pin {p}: the {soc} has GPIO 0 to {}", count - 1)) }
    })?;

    Ok(())
}

/// A named line that nothing reads is a mistake: the line that was meant is still what it was.
pub(super) fn unread(spec: &WiringSpec, display: bool) -> Check {
    let mut read: Vec<&str> = vec!["powered"];
    if !display { read.push("backlight"); }
    lines(spec, &mut |_, l| { names(l, spec, &mut read); Ok(()) })?;
    read.extend(spec.outputs.iter().map(String::as_str));
    if let Some(l) = &spec.load { read.extend(l.terms.iter().map(|t| t.of.as_str())); }
    if let Some(n) = spec.lines.keys().find(|n| !read.contains(&n.as_str())) { return Err(format!("line {n}: nothing reads it")); }
    Ok(())
}

/// The members of a device whose values the schema takes as text.
pub fn device(d: &crate::DeviceInfo) -> Check {
    const PARTS: &[&str] = &["power", "battery", "imu", "rtc", "env", "light", "mag", "sd", "touch", "mic", "speaker", "leds", "wifi", "camera"];
    if d.id.is_empty() || !d.id.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b)) { return Err(format!("id {:?}: letters, digits, `-`, `_` and `.`", d.id)); }
    if let Some(p) = d.parts.iter().find(|p| !PARTS.contains(&p.as_str())) { return Err(format!("parts: {p:?} is none of {}", PARTS.join(", "))); }
    if let Some(p) = d.panels.iter().find(|p| chips::display::spec_named(p).is_none() && !d.wiring.iter().flat_map(|w| &w.part).any(|x| x.glass.as_ref().is_some_and(|g| g.name == **p))) { return Err(format!("panels: {p:?} is no panel spec and no part's `glass`")); }
    let c = &d.chip;
    if chip_pins(&c.soc) == 0 { return Err(format!("chip.soc {:?}: one of {}", c.soc, SOCS.iter().map(|s| s.0).collect::<Vec<_>>().join(", "))); }
    if !(1..=128).contains(&c.flash_mb) || !c.flash_mb.is_power_of_two() { return Err(format!("chip.flash_mb {}: a power of two, 1 to 128", c.flash_mb)); }
    if c.psram_mb != 0 && (c.psram_mb > 64 || !c.psram_mb.is_power_of_two()) { return Err(format!("chip.psram_mb {}: 0 or a power of two up to 64", c.psram_mb)); }
    c.psram_mode()?;
    if let Some(f) = &c.flash { if f != "octal" && f != "quad" { return Err(format!("chip.flash {f:?}: quad or octal")); } }
    let hex = |s: &str| s.len().is_multiple_of(2) && !s.is_empty() && s.bytes().all(|b| b.is_ascii_hexdigit());
    if let Some(f) = &c.flash_id { if f.len() != 6 || !hex(f) { return Err(format!("chip.flash_id {f:?}: three bytes in hex")); } }
    if let Some(u) = &c.efuse_user_data { if u.len() > 64 || !hex(u) { return Err(format!("chip.efuse_user_data {u:?}: up to 32 bytes in hex")); } }

    let l = &d.look;
    let one_of = |what: &str, v: &str, known: &[&str]| if known.contains(&v) { Ok(()) } else { Err(format!("look.{what} {v:?}: one of {}", known.join(", "))) };
    one_of("screen_shape", &l.screen_shape, &["rect", "round"])?;
    one_of("screen_kind", &l.screen_kind, &["backlit", "emissive", "led", "reflective", "epaper"])?;
    for h in &l.holes { one_of("holes.shape", &h.shape, &["rect", "round"])?; }
    if ![0, 90, 180, 270].contains(&l.screen_rotation) { return Err(format!("look.screen_rotation {}: 0, 90, 180 or 270", l.screen_rotation)); }
    if !(l.width > 0.0 && l.height > 0.0) { return Err("look: `width` and `height` are above 0".into()); }
    if l.pixels.iter().any(|&p| p > 8192) || l.touch.is_some_and(|t| t.contains(&0)) { return Err("look: `pixels` or `touch` out of range".into()); }
    unique("look key", l.keys.iter().map(|k| k.id.as_str()))?;
    for p in &d.usb {
        // a connector the page does not draw goes by one of these names
        if !["usb", "uart"].contains(&p.port.as_str()) && !l.ports.iter().any(|x| x.id == p.port) { return Err(format!("usb.port {:?}: usb, uart or one of look.ports", p.port)); }
        if let Some(c) = p.chip.as_ref().filter(|_| p.ids().is_none()) { return Err(format!("usb.chip {c:?}: a bridge chip without known ids: add it to `BRIDGES` (info.rs) or give `vid` and `pid`")); }
        if p.uart > 4 { return Err(format!("usb.uart {}: 0 to 4", p.uart)); }
    }
    unique("usb port", d.usb.iter().map(|p| p.port.as_str()))?;
    let Some(w) = &d.wiring else { return Ok(()) };
    if let Some(o) = w.outputs.iter().find(|o| !w.lines.contains_key(*o)) { return Err(format!("output {o:?} is no line of [wiring.lines]")); }
    for lamp in &l.lamps {
        let wired = match lamp.source.strip_prefix("strip:") {
            Some(s) => s.split_once(':').is_some_and(|(id, n)| n.parse::<usize>().is_ok_and(|n| {
                w.strip.iter().any(|s| s.id == id && n < s.leds) || w.part.iter().any(|p| p.strip.as_deref() == Some(id) && p.leds.is_none_or(|leds| n < leds))
            })),
            None => w.outputs.contains(&lamp.source),
        };
        if !wired { return Err(format!("look.lamps source {:?}: no such output or LED", lamp.source)); }
    }
    for k in &l.keys {
        // the power chip's key is `power` without a wiring of its own
        if k.touch.is_none() && k.id != "power" && !w.key.iter().any(|x| x.id == k.id) { return Err(format!("look key {}: no `key` wires it", k.id)); }
    }
    Ok(())
}
