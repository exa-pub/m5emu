//! A `Board` assembled from a device's `wiring`.
use super::registry::{self, Made};
use super::wiring::{CLine, Compiler, DataWiring, Parts, RailLines, Target};
use super::{check, HookDef, Level, Line, PartSpec, WiringSpec};
use crate::{Board, DeviceInfo, I2cBus, Key, SdPins, Shared, SpiBus, TouchMount, EXT_PIN, NC, NO_PIN};
use chips::display::{spec_named, PanelSpec};
use chips::storage::sdcard::SdCard;

fn panel_of(info: &'static DeviceInfo, p: &'static PartSpec) -> Result<PanelSpec, String> {
    if let Some(g) = &p.glass {
        let base = spec_named(&g.base).ok_or_else(|| format!("{}: no panel spec {:?}", p.id, g.base))?;
        let mut s = base.glass(&g.name, g.width, g.height, g.x, g.y);
        if let Some(v) = g.mem_width { s.mem_width = v; }
        if let Some(v) = g.mem_height { s.mem_height = v; }
        if let Some(v) = g.swap_xy { s.swap_xy = v; }
        if let Some(v) = g.rows_reversed { s.rows_reversed = v; }
        if let Some(v) = g.cols_reversed { s.cols_reversed = v; }
        if let Some(v) = g.upside_down { s.upside_down = v; }
        if let Some(v) = g.bgr_glass { s.bgr_glass = v; }
        if let Some(v) = g.ips { s.ips = v; }
        return Ok(s);
    }
    let name = p.panel.as_deref().or(info.panels.first().map(String::as_str)).ok_or_else(|| format!("{}: no `panel` and the device lists no `panels`", p.id))?;
    spec_named(name).ok_or_else(|| format!("{}: no panel spec {name:?}", p.id))
}

/// The kind of the bus part `p` is on.
fn bus_kind<'a>(spec: &'a WiringSpec, p: &PartSpec) -> Option<&'a str> {
    p.bus.as_ref().and_then(|b| spec.bus.iter().find(|x| &x.id == b)).map(|b| b.kind.as_str())
}

/// Is `p` a display controller on an SPI or i80 bus (its panel from `panel` or `glass`; a QSPI one
/// has no `dc`)? Every chip on such a bus but a card and the SPI slaves of the registry is.
fn spi_panel(spec: &WiringSpec, p: &PartSpec) -> bool {
    !p.chip.is_empty() && p.chip != "sdcard" && p.hook.is_none() && !registry::SPI_SLAVES.contains(&p.chip.as_str()) && matches!(bus_kind(spec, p), Some("spi" | "i80"))
}

/// Is `p` a display the SoC's RGB, DSI or HUB75 lines drive (no chip of the registry)?
fn own_display(spec: &WiringSpec, p: &PartSpec) -> bool { matches!(bus_kind(spec, p), Some("rgb" | "dsi" | "hub75")) }

/// The number of a bus line something besides the SoC drives: `EXT_PIN` plus the expander pin
/// it is, where it is one and that number is free, else the next free from `EXT_PIN + 32`.
fn ext_number(taken: &[(u8, CLine)], l: &CLine) -> u8 {
    let free = |n: u8| !taken.iter().any(|t| t.0 == n);
    Compiler::expander_pin(l).map(|p| EXT_PIN + p).filter(|&n| free(n)).unwrap_or_else(|| (EXT_PIN + 32..=u8::MAX - 1).find(|&n| free(n)).unwrap_or(u8::MAX - 1))
}

/// An analog stage after a codec's output (a speaker amplifier) as the board's lines switch it:
/// while its supply is off, its reset asserted or its enable released, nothing comes out of it;
/// otherwise its model's playback path, or without a model its input unchanged. The codec before
/// it keeps its supply and its registers either way, and its capture side runs on.
#[derive(emu_snap::Snap)]
pub(crate) struct Stage { model: Option<Shared<dyn chips::audio::AudioChip + Send>>, supplied: bool, enabled: bool, reset: bool }
impl chips::audio::AudioChip for Stage {
    fn playback(&self) -> chips::audio::Path {
        use chips::audio::{Path, Port, Src};
        if !self.supplied || !self.enabled || self.reset { return Path::OFF; }
        match &self.model {
            Some(m) => m.lock().unwrap().playback(),
            None => Path { on: true, muted: false, gain_db: [0.0; 2], route: [Src::Left, Src::Right], port: Port::I2S16 },
        }
    }
}

/// The board of `info` from its `wiring`, with `hooks` for the parts the data says are hooks.
pub fn build(info: &'static DeviceInfo, hooks: &[HookDef]) -> Result<Board, String> {
    let spec: &'static WiringSpec = info.wiring.as_ref().ok_or("no [wiring]")?;
    let bus_of = |p: &PartSpec, kind: &str| -> Result<usize, String> {
        let id = p.bus.as_deref().ok_or_else(|| format!("{}: no bus", p.id))?;
        let b = spec.bus.iter().position(|b| b.id == id).ok_or_else(|| format!("{}: no bus {id:?}", p.id))?;
        if spec.bus[b].kind != kind { return Err(format!("{}: bus {id:?} is {}, not {kind}", p.id, spec.bus[b].kind)); }
        Ok(b)
    };
    check::buses(spec)?;
    for b in &spec.bus {
        if b.kind == "dvp" && (b.pclk.is_none() || b.vsync.is_none() || b.href.is_none()) { return Err(format!("bus {}: a DVP bus has pclk, vsync and href", b.id)); }
    }

    // ---------------------------------------------------------------- the parts
    let mut made: Vec<Option<Made>> = Vec::new();
    let mut hook_parts: Vec<Box<dyn super::Hook>> = Vec::new();
    let mut hook_of: Vec<Option<usize>> = Vec::new();
    for p in &spec.part {
        check::numbers(p)?;
        if let Some(h) = &p.hook {
            let (_, make) = hooks.iter().find(|(n, _)| n == h).ok_or_else(|| format!("{}: no hook {h:?} registered by the family", p.id))?;
            hook_of.push(Some(hook_parts.len()));
            hook_parts.push(make());
            made.push(None);
            continue;
        }
        hook_of.push(None);
        if p.chip.is_empty() || p.chip == "microphone" || p.chip == "sdcard" || spi_panel(spec, p) || own_display(spec, p) { made.push(None); continue; }
        let panel = if ["ssd1306", "sh1106"].contains(&p.chip.as_str()) { Some(panel_of(info, p)?) } else { None };
        made.push(Some(registry::make(p, panel, p.size.or(info.look.touch)).map_err(|e| format!("{}: {e}", p.id))?));
    }
    let roles: Vec<check::Role> = spec.part.iter().zip(&made).map(|(p, m)| {
        let has = |f: fn(&Made) -> bool| m.as_ref().is_some_and(f);
        check::Role {
            modelled: !p.chip.is_empty(), hook: p.hook.is_some(), display: !p.chip.is_empty() && (spi_panel(spec, p) || own_display(spec, p)) || has(|m| m.display.is_some()),
            touch: has(|m| m.touch.is_some()), camera: has(|m| m.camera.is_some()), card: p.chip == "sdcard", uart: has(|m| m.uart.is_some()),
            i2c: has(|m| m.i2c.is_some()), spi: has(|m| m.spi.is_some()), enable: has(|m| m.enable.is_some()), monitor: has(|m| m.monitor.is_some()), leds: has(|m| m.leds.is_some()),
            power: has(|m| m.power.is_some()), audio: p.chip == "microphone" || has(|m| m.audio_in.is_some() || m.audio_out.is_some() || m.chip_in.is_some() || m.chip_out.is_some()),
            inputs: has(|m| !m.inputs.is_empty()),
        }
    }).collect();
    check::wiring(spec, &info.chip.soc, &roles)?;
    let has_display = roles.iter().any(|r| r.display);
    let parts = Parts {
        ids: spec.part.iter().map(|p| p.id.as_str()).collect(),
        power: made.iter().map(|m| m.as_ref().and_then(|m| m.power.clone())).collect(),
        expander: made.iter().map(|m| m.as_ref().and_then(|m| m.expander.clone())).collect(),
        touch: made.iter().map(|m| m.as_ref().and_then(|m| m.touch.clone())).collect(),
        rtc: made.iter().map(|m| m.as_ref().and_then(|m| m.rtc.clone())).collect(),
        hook: hook_of.clone(),
        hook_outs: hook_parts.iter().map(|h| h.outs()).collect(),
        int: made.iter().map(|m| m.as_ref().is_some_and(|m| m.int.is_some())).collect(),
        outs: made.iter().map(|m| m.as_ref().and_then(|m| m.outs.as_ref().map(|o| o.1))).collect(),
        display: spec.part.iter().enumerate().position(|(i, p)| (!p.chip.is_empty() || p.hook.is_some()) && (spi_panel(spec, p) || own_display(spec, p) || made[i].as_ref().is_some_and(|m| m.display.is_some()))),
    };
    let held_keys: Vec<&'static super::KeySpec> = spec.key.iter().filter(|k| k.active == Some(Level::High) || k.toggle).collect();
    let c = Compiler::new(spec, &parts, held_keys.iter().map(|k| k.id.as_str()).collect());
    let line = |l: &'static Line, what: &str, p: &PartSpec| c.line(l).map_err(|e| format!("{} {what}: {e}", p.id));
    let opt = |l: &'static Option<Line>, what: &str, p: &PartSpec| l.as_ref().map(|l| line(l, what, p)).transpose();

    let mut rails = RailLines::default();
    let mut enables = Vec::new();
    let mut monitors = Vec::new();
    let mut camera_lines = None;
    let mut camera_pins = (None, None);
    let mut ext: Vec<(u8, CLine)> = Vec::new();
    let mut cs_pin: Vec<Option<u8>> = Vec::new();
    let mut display = None;
    let mut hook_inputs = Vec::new();
    // the analog stages after a codec (`after`) whose own lines switch them, by part
    let mut stages: Vec<Option<Shared<dyn chips::audio::AudioChip + Send>>> = vec![None; spec.part.len()];
    // a stage's supply, enable and reset reach only what comes out of it
    let mut stage = |i: usize, model: Option<Shared<dyn chips::audio::AudioChip + Send>>, supply: Option<CLine>, enable: Option<CLine>, reset: Option<CLine>, enables: &mut Vec<(Box<dyn Fn(bool) + Send>, CLine)>| {
        let st = crate::shared(Stage { model, supplied: true, enabled: true, reset: false });
        let set = |f: fn(&mut Stage, bool)| { let st = st.clone(); Box::new(move |on: bool| f(&mut st.lock().unwrap(), on)) as Box<dyn Fn(bool) + Send> };
        if let Some(l) = supply { enables.push((set(|s, on| s.supplied = on), l)); }
        if let Some(l) = enable { enables.push((set(|s, on| s.enabled = on), l)); }
        if let Some(l) = reset { enables.push((set(|s, on| s.reset = on), l)); }
        stages[i] = Some(st);
    };
    for (i, p) in spec.part.iter().enumerate() {
        if let Some(l) = opt(&p.analog_supply, "analog_supply", p)? {
            if p.din.is_some() { rails.audio_in_analog.push(l.clone()); }
            if p.dout.is_some() { rails.audio_out_analog.push(l); }
        }
        if p.chip.is_empty() && p.hook.is_none() {
            // a part without a model: its lines are checked; an I2S amplifier's supply, reset and
            // enable decide whether the I2S output it plays is heard, an analog stage's whether
            // what reaches it goes on
            for l in [&p.backlight, &p.pwdn, &p.cs] { opt(l, "line", p)?; }
            let (reset, supply, enable) = (opt(&p.reset, "reset", p)?, opt(&p.supply, "supply", p)?, opt(&p.enable, "enable", p)?);
            if p.din.is_some() { rails.audio_in.extend(supply.clone()); rails.audio_in_reset.extend(reset.clone()); }
            if p.after.is_some() { stage(i, None, supply, enable, reset, &mut enables); }
            else if p.dout.is_some() { rails.audio_out.extend(supply.into_iter().chain(enable)); rails.audio_out_reset.extend(reset); }
            cs_pin.push(None);
            continue;
        }
        let is_display = spi_panel(spec, p) || own_display(spec, p) || made[i].as_ref().is_some_and(|m| m.display.is_some());
        let is_touch = made[i].as_ref().is_some_and(|m| m.touch.is_some());
        let (reset, supply) = (opt(&p.reset, "reset", p)?, opt(&p.supply, "supply", p)?);
        // a select on a SoC pin, or a line something else drives
        cs_pin.push(match &p.cs {
            None => None,
            Some(l) => {
                let cl = line(l, "cs", p)?;
                match Compiler::plain_pin(&cl, true) {
                    Some(pin) => Some(pin),
                    None => { let n = ext_number(&ext, &cl); ext.push((n, cl)); Some(n) }
                }
            }
        });
        if is_display && display.is_none() {
            display = Some(i);
            rails.panel_power.extend(supply.clone());
            rails.panel_reset.extend(reset.clone());
            rails.backlight = opt(&p.backlight, "backlight", p)?;
        } else if p.backlight.is_some() { return Err(format!("{}: a backlight belongs to the board's display", p.id)); }
        if p.chip == "sdcard" { rails.card_power.extend(supply.clone()); }
        if is_touch { rails.touch_reset.extend(reset.clone()); }
        if p.din.is_some() { rails.audio_in.extend(supply.clone()); rails.audio_in_reset.extend(reset.clone()); }
        if p.after.is_some() {
            if supply.is_some() || reset.is_some() {
                let model = made[i].as_ref().and_then(|m| m.analog.clone()).ok_or_else(|| format!("{}: {} is no analog stage", p.id, p.chip))?;
                stage(i, Some(model), supply.clone(), None, reset.clone(), &mut enables);
            }
        } else if p.dout.is_some() { rails.audio_out.extend(supply.clone()); rails.audio_out_reset.extend(reset.clone()); }
        if let Some(h) = hook_of[i] {
            for (name, l) in &p.chip_inputs {
                let n = hook_parts[h].ins().iter().find(|n| *n == name).ok_or_else(|| format!("{}: the hook has no input {name:?}", p.id))?;
                hook_inputs.push((h, *n, line(l, name, p)?));
            }
            continue;
        }
        for (name, l) in &p.chip_inputs {
            let k = made[i].as_ref().and_then(|m| m.inputs.iter().position(|x| x.0 == name)).ok_or_else(|| format!("{}: {} has no input {name:?}", p.id, p.chip))?;
            let set = made[i].as_mut().unwrap().inputs.remove(k).1;
            enables.push((set, line(l, name, p)?));
        }
        if let Some(l) = opt(&p.enable, "enable", p)? {
            let set = made[i].as_mut().and_then(|m| m.enable.take()).ok_or_else(|| format!("{}: {} has no enable input", p.id, p.chip))?;
            enables.push((set, l));
        }
        if !p.measures.is_empty() {
            let set = made[i].as_mut().and_then(|m| m.monitor.take()).ok_or_else(|| format!("{}: {} measures nothing", p.id, p.chip))?;
            let points = p.measures.iter().map(|s| {
                let (part, point) = s.split_once('.').ok_or_else(|| format!("{}: measures {s:?}: part.battery or part.input", p.id))?;
                let j = parts.ids.iter().position(|x| *x == part).filter(|&j| parts.power[j].is_some()).ok_or_else(|| format!("{}: {part:?} is no power chip", p.id))?;
                if !["battery", "input"].contains(&point) { return Err(format!("{}: measures {s:?}: battery or input", p.id)); }
                Ok((j, point))
            }).collect::<Result<Vec<_>, String>>()?;
            monitors.push((set, points, p.shunt_mohm.unwrap_or(10.0)));
        }
        if made[i].as_ref().is_some_and(|m| m.camera.is_some()) {
            let pwdn = opt(&p.pwdn, "pwdn", p)?;
            let (pp, rp) = (pwdn.as_ref().and_then(|l| Compiler::plain_pin(l, true)), reset.as_ref().and_then(|l| Compiler::plain_pin(l, false)));
            camera_pins = (pp, rp);
            let (pl, rl) = (pwdn.filter(|_| pp.is_none()), reset.clone().filter(|_| rp.is_none()));
            if pl.is_some() || rl.is_some() { camera_lines = Some((pl, rl)); }
        } else if p.pwdn.is_some() { return Err(format!("{}: pwdn is a camera's", p.id)); }
    }
    // bus pins that lines drive, after the selects (a 3-wire SPI's data before its clock: the
    // names in order)
    let mut bus_lines: Vec<(usize, &str, u8)> = Vec::new();
    for (j, b) in spec.bus.iter().enumerate() {
        for (name, l) in &b.lines {
            if b.kind != "spi" || !["sclk", "mosi", "miso"].contains(&name.as_str()) { return Err(format!("bus {}: lines: {name:?} (an spi bus's sclk, mosi, miso)", b.id)); }
            let cl = c.line(l).map_err(|e| format!("bus {} {name}: {e}", b.id))?;
            let n = ext_number(&ext, &cl);
            ext.push((n, cl));
            bus_lines.push((j, name, n));
        }
    }
    if let Some(l) = spec.lines.get("powered") { rails.powered = Some(c.line(l)?); }
    rails.backlight_default = if display.is_some() { 1.0 } else { 0.0 };
    // a board without a display may still say what it reports as its backlight
    if display.is_none() { if let Some(l) = spec.lines.get("backlight") { rails.backlight = Some(c.line(l)?); } }
    let inputs = spec.input.iter().map(|inp| {
        let l = c.line(&inp.from).map_err(|e| format!("input to {}: {e}", inp.to))?;
        let to = if let Some(n) = inp.to.strip_prefix("gpio") { Target::Pin(n.parse().map_err(|_| format!("input to {:?}", inp.to))?) } else {
            let (part, pin) = inp.to.split_once('.').ok_or_else(|| format!("input to {:?}: gpioN or part.pN", inp.to))?;
            let j = parts.ids.iter().position(|x| *x == part).filter(|&j| parts.expander[j].is_some()).ok_or_else(|| format!("input to {:?}: no expander {part:?}", inp.to))?;
            Target::Expander(j, pin.strip_prefix('p').and_then(|n| n.parse().ok()).filter(|n| parts.expander[j].as_ref().is_some_and(|e| *n < e.lock().unwrap().pins())).ok_or_else(|| format!("input to {:?}: no such pin", inp.to))?)
        };
        Ok((to, l))
    }).collect::<Result<Vec<_>, String>>()?;
    let analog = spec.analog.iter().map(|a| Ok((a.pin, c.line(&a.from).map_err(|e| format!("analog pin {}: {e}", a.pin))?))).collect::<Result<Vec<_>, String>>()?;
    let mut held = Vec::new();
    for k in &held_keys {
        // without a pin the key reaches the board only through `key.<id>`
        held.push((k.pin.unwrap_or(NO_PIN), false));
    }
    let toggles: Vec<bool> = held_keys.iter().map(|k| k.toggle).collect();
    let hook_keys = spec.key.iter().filter_map(|k| k.hook.as_ref().map(|h| (k, h))).map(|(k, h)| {
        let j = spec.part.iter().position(|p| p.id == *h).and_then(|j| hook_of[j]).ok_or_else(|| format!("key {}: no hook part {h:?}", k.id))?;
        Ok((k.id.as_str(), j))
    }).collect::<Result<Vec<_>, String>>()?;
    let uart_supply = spec.part.iter().enumerate().filter(|(i, _)| made[*i].as_ref().is_some_and(|m| m.uart.is_some()))
        .filter_map(|(_, p)| opt(&p.supply, "supply", p).transpose()).collect::<Result<Vec<_>, _>>()?;
    let (mut coprocessor, mut enable_pin) = (None, None);
    if let Some(cp) = &spec.coprocessor {
        let l = c.line(&cp.enable).map_err(|e| format!("coprocessor enable: {e}"))?;
        match Compiler::plain_pin(&l, true) { Some(pin) => enable_pin = Some(pin), None => coprocessor = Some(l) }
    }
    let touch_int = spec.part.iter().enumerate().filter_map(|(i, p)| p.int_from.as_ref().map(|l| (i, p, l))).map(|(i, p, l)| {
        let t = made[i].as_ref().and_then(|m| m.touch.clone()).ok_or_else(|| format!("{}: int_from on a part that is no touch panel", p.id))?;
        Ok((t, line(l, "int_from", p)?))
    }).collect::<Result<Vec<_>, String>>()?;
    // chips on I2C whose supply is switched, or an audio part's reset driven: a gate each, on while
    // they can answer (a chip held in its hardware reset does not acknowledge: a guess for the
    // AW88298, the only one wired so)
    let mut gates: Vec<(usize, crate::PowerGate, Option<CLine>, Option<CLine>)> = Vec::new();
    for (i, p) in spec.part.iter().enumerate() {
        let Some(m) = made[i].as_ref().filter(|m| m.i2c_powered.is_some()) else { continue };
        let audio = m.audio_in.is_some() || m.audio_out.is_some() || m.chip_in.is_some();
        let reset = if audio { opt(&p.reset, "reset", p)? } else { None };
        if p.supply.is_some() || reset.is_some() { gates.push((i, crate::power_gate(false), opt(&p.supply, "supply", p)?, reset)); }
    }
    let ints = made.iter_mut().map(|m| m.as_mut().and_then(|m| m.int.take())).collect();
    let outs = made.iter_mut().map(|m| m.as_mut().and_then(|m| m.outs.take().map(|o| o.0))).collect();
    let latch = spec.key.iter().filter(|k| k.latch).map(|k| k.id.as_str()).collect();
    let keypad = spec.key.iter().filter_map(|k| k.keypad.as_ref().map(|c| (k, c))).map(|(k, c)| {
        let f = spec.part.iter().position(|p| &p.id == c).and_then(|j| made[j].as_ref()?.keypad.clone()).ok_or_else(|| format!("key {}: {c:?} is no keyboard controller", k.id))?;
        let [row, col] = k.cell.ok_or_else(|| format!("key {}: a keypad key needs its `cell`", k.id))?;
        Ok((k.id.as_str(), f, row, col))
    }).collect::<Result<Vec<_>, String>>()?;
    let wiring = DataWiring::new(&c, hook_parts, held, hook_keys, latch, rails, enables, monitors, inputs, camera_lines, ext)?.with_parts(ints, outs, uart_supply, coprocessor, touch_int, gates.iter().map(|g| (g.1.clone(), g.2.clone(), g.3.clone())).collect())
        .with_hooks(hook_inputs, keypad).with_analog(analog);
    check::unread(spec, has_display)?;
    let mut wiring = wiring;
    wiring.toggles = toggles;
    drop(c);

    // ---------------------------------------------------------------- the board
    let mut board = Board::with_wiring(info, Box::new(wiring));
    let mut i2c: Vec<(usize, I2cBus)> = Vec::new();
    let mut spi: Vec<(usize, SpiBus)> = Vec::new();
    for (j, b) in spec.bus.iter().enumerate() {
        let need = |v: Option<u8>, n: &str| v.ok_or_else(|| format!("bus {}: no {n}", b.id));
        // a bus only parts listed for their pins sit on (a socket or camera not modelled) is built
        // as nothing, as they are
        let on: Vec<&PartSpec> = spec.part.iter().filter(|p| p.bus.as_deref() == Some(&b.id) || p.spi.as_deref() == Some(&b.id)).collect();
        if !on.is_empty() && on.iter().all(|p| p.chip.is_empty() && p.hook.is_none()) { continue; }
        match b.kind.as_str() {
            "i2c" => i2c.push((j, I2cBus::new(need(b.sda, "sda")?, need(b.scl, "scl")?))),
            "spi" => {
                let line = |n: &str| bus_lines.iter().find(|x| x.0 == j && x.1 == n).map(|x| x.2);
                spi.push((j, SpiBus::new(line("sclk").or(b.sclk).ok_or_else(|| format!("bus {}: no sclk", b.id))?, line("mosi").or(b.mosi).ok_or_else(|| format!("bus {}: no mosi", b.id))?,
                                         line("miso").or(b.miso))));
            }
            "i80" => {
                let data: [u8; 8] = b.data.clone().try_into().map_err(|_| format!("bus {}: an i80 bus has 8 data lines", b.id))?;
                spi.push((j, SpiBus::i80(need(b.wr, "wr")?, data)));
            }
            _ => {}
        }
    }
    let card = |p: &PartSpec| match p.megabytes.unwrap_or(64) { 0 => None, mb => Some(SdCard::formatted(mb)) };
    for (i, p) in spec.part.iter().enumerate() {
        if let (Some(m), Some(host)) = (&made[i], &p.behind) {
            let j = spec.part.iter().position(|q| &q.id == host).ok_or_else(|| format!("{}: behind {host:?}: no such part", p.id))?;
            let attach = made[j].as_ref().and_then(|h| h.aux.as_ref()).ok_or_else(|| format!("{}: {host:?} has no auxiliary I2C interface", p.id))?;
            let dev = m.on_aux.as_ref().ok_or_else(|| format!("{}: {} is no I2C chip", p.id, p.chip))?;
            attach(p.address.ok_or_else(|| format!("{}: no address", p.id))?, dev());
        } else if let Some(m) = &made[i] {
            // on I2C where it has an address (an XU316 can be an SPI slave alone)
            if let (Some(put), true) = (&m.i2c, p.address.is_some() || !p.addresses.is_empty() || m.spi.is_none()) {
                let b = bus_of(p, "i2c")?;
                let addr = p.address.or(p.addresses.first().copied()).ok_or_else(|| format!("{}: no address", p.id))?;
                let slot = i2c.iter_mut().find(|x| x.0 == b).unwrap();
                let bus = std::mem::replace(&mut slot.1, I2cBus::new(0, 0));
                slot.1 = match (gates.iter().find(|g| g.0 == i), &m.i2c_powered) { (Some(g), Some(gated)) => gated(bus, addr, &g.1), _ => put(bus, addr) };
            }
            if let Some(put) = &m.spi {
                let b = match &p.spi {
                    Some(id) => spec.bus.iter().position(|x| &x.id == id && x.kind == "spi").ok_or_else(|| format!("{}: no spi bus {id:?}", p.id))?,
                    None => bus_of(p, "spi")?,
                };
                let cs = cs_pin[i].ok_or_else(|| format!("{}: no cs", p.id))?;
                let slot = spi.iter_mut().find(|x| x.0 == b).unwrap();
                slot.1 = put(std::mem::replace(&mut slot.1, SpiBus::new(0, 0, None)), cs, p.busy);
            }
        } else if own_display(spec, p) {
            if bus_kind(spec, p) == Some("hub75") {
                let b = &spec.bus[bus_of(p, "hub75")?];
                let pins: [u8; chips::display::hub75::line::COUNT] = b.data.clone().try_into().map_err(|_| format!("bus {}: a HUB75 bus has 14 lines", b.id))?;
                let m = p.matrix.as_ref().ok_or_else(|| format!("{}: a HUB75 matrix needs `matrix`", p.id))?;
                use chips::display::hub75::{Hub75Panel, ShiftDriver};
                let driver = match p.chip.as_str() { "fm6126a" => ShiftDriver::Fm6126a, "hub75" => ShiftDriver::Generic, o => return Err(format!("{}: {o:?} drives no HUB75 matrix (fm6126a, hub75)", p.id)) };
                let places: Vec<(usize, usize)> = m.places.iter().map(|[x, y]| (*x, *y)).collect();
                let panel = crate::shared(Hub75Panel::new(&m.name, driver, m.panel[0], m.panel[1], &places, m.glass[0], m.glass[1]));
                board = board.with_hub75(&panel, pins);
            } else {
                board.display_chip = Some(crate::shared(chips::display::Panel::new(panel_of(info, p)?)));
            }
        } else if spi_panel(spec, p) {
            let b = bus_of(p, bus_kind(spec, p).unwrap_or("spi"))?;
            let spec_ = panel_of(info, p)?;
            let (cs, dc) = (cs_pin[i].unwrap_or(NO_PIN), p.dc.unwrap_or(NO_PIN));
            let slot = spi.iter_mut().find(|x| x.0 == b).unwrap();
            let bus = std::mem::replace(&mut slot.1, SpiBus::new(0, 0, None));
            let bus = match p.busy { Some(busy) => bus.panel_with_busy(spec_, cs, dc, busy), None => bus.panel(spec_, cs, dc) };
            slot.1 = match p.te { Some(te) => bus.te(te), None => bus };
        } else if p.chip == "sdcard" {
            let b = p.bus.as_deref().and_then(|id| spec.bus.iter().position(|x| x.id == id)).ok_or_else(|| format!("{}: no bus", p.id))?;
            if spec.bus[b].kind == "sdmmc" {
                let bs = &spec.bus[b];
                let mut data = [NC; 4];
                for (k, &d) in bs.data.iter().enumerate().take(4) { data[k] = d; }
                board = board.with_sd_card(SdPins { clk: bs.clk.ok_or("sdmmc: no clk")?, cmd: bs.cmd.ok_or("sdmmc: no cmd")?, data }, card(p));
            } else {
                let cs = cs_pin[i].ok_or_else(|| format!("{}: no cs", p.id))?;
                let slot = spi.iter_mut().find(|x| x.0 == b).ok_or_else(|| format!("{}: bus is not spi", p.id))?;
                slot.1 = std::mem::replace(&mut slot.1, SpiBus::new(0, 0, None)).card(cs, card(p));
            }
        }
    }
    // the roles the chips play for the page and the host commands
    for (i, p) in spec.part.iter().enumerate() {
        let Some(m) = &made[i] else { continue };
        if let Some(c) = &m.power { if board.pmic.is_none() && p.power_chip != Some(false) { board.pmic = Some(c.clone()); } }
        if let Some(c) = &m.rtc { board.rtc = Some(c.clone()); }
        if let Some(c) = &m.imu { board.imu = Some(c.clone()); }
        if let Some(c) = &m.env { board.env = Some(c.clone()); }
        if let Some(c) = &m.light { board.light = Some(c.clone()); }
        if let Some(c) = &m.mag { board.mag = Some(c.clone()); }
        if let Some(c) = &m.display { board.display_chip = Some(c.clone()); }
        if let Some(c) = &m.touch {
            let [w, h] = p.size.or(info.look.touch).ok_or_else(|| format!("{}: no size and the look has no touch", p.id))?;
            board = board.with_touch_shared(c.clone(), p.int, w, h);
            if let Some(mt) = p.mount { board = board.touch_mounted(TouchMount { swap_xy: mt.swap_xy, mirror_x: mt.mirror_x, mirror_y: mt.mirror_y }); }
        }
        if let Some(c) = &m.camera {
            board = board.with_camera_shared(c.clone(), m.type_name, camera_pins.0, camera_pins.1);
            if let Some(b) = p.dvp.as_ref().and_then(|id| spec.bus.iter().find(|b| &b.id == id)) {
                let data: [u8; 8] = b.data.clone().try_into().map_err(|_| format!("bus {}: a DVP bus has 8 data lines", b.id))?;
                board = board.camera_on_dvp(esp_soc::board::DvpPins { pclk: b.pclk.unwrap_or(NO_PIN), vsync: b.vsync.unwrap_or(NO_PIN), href: b.href.unwrap_or(NO_PIN), data });
            }
        }
        if let Some(u) = &m.uart {
            let b = &spec.bus[bus_of(p, "uart")?];
            let need = |v: Option<u8>, n: &str| v.ok_or_else(|| format!("bus {}: no {n}", b.id));
            board = board.with_uart_shared(need(b.tx, "tx")?, need(b.rx, "rx")?, u.clone(), m.type_name);
            for l in &p.uart_lines {
                let by_part = match l.by.as_deref() { None | Some("soc") => false, Some("part") => true, Some(o) => return Err(format!("{}: uart line {}: by {o:?}: soc or part", p.id, l.name)) };
                let known = u.lock().unwrap().line_names();
                if !known.contains(&(l.name.as_str(), by_part)) {
                    return Err(format!("{}: uart line {:?} driven by the {}: {} has {known:?} (name, driven by the part)", p.id, l.name, if by_part { "part" } else { "SoC" }, p.chip));
                }
                board = board.with_uart_line(l.pin, &l.name, by_part);
            }
        } else if !p.uart_lines.is_empty() { return Err(format!("{}: uart_lines on a part that is no UART part", p.id)); }
        if let Some(u) = &m.usb { board = board.with_usb_shared(u.clone(), m.type_name); }
    }
    // what loses its registers with the board's supply: not a power chip or a fuel gauge, which the
    // cell feeds, nor a clock, which its own does; an audio part, a camera and the parts on a
    // UART, USB or SPI are told of their supply themselves
    for (i, m) in made.iter_mut().enumerate() {
        let Some(m) = m else { continue };
        let own = m.power.is_some() || m.rtc.is_some() || m.camera.is_some() || m.uart.is_some() || m.usb.is_some() || m.spi.is_some()
            || m.audio_in.is_some() || m.audio_out.is_some() || m.chip_in.is_some() || m.display.is_some();
        if own { continue; }
        if let Some(state) = m.state.take() { board = board.with_cold_start(state, gates.iter().find(|g| g.0 == i).map(|g| g.1.clone())); }
    }
    if let Some(cp) = &spec.coprocessor {
        board = board.with_coprocessor(esp_soc::coproc::CoprocessorWiring { soc: &cp.soc, enable_pin: enable_pin.unwrap_or(esp_soc::coproc::BOARD_ENABLE), sdio_slot: cp.sdio_slot, flash_mb: cp.flash_mb });
    }
    // the audio lines, in the order of the parts
    for (i, p) in spec.part.iter().enumerate() {
        if p.chip.is_empty() { continue; }
        if let Some(din) = p.din {
            board = match &made[i] {
                None if p.chip == "microphone" => board.with_microphone(din),
                Some(m) if m.audio_in.is_some() => board.with_audio_in_shared(din, m.audio_in.clone().unwrap(), m.type_name),
                Some(Made { chip_in: Some(f), ptr, .. }) => { let (s, name) = f(); board.with_audio_in_shared(din, s, name).chip_side_at(*ptr, true, din) }
                _ => return Err(format!("{}: {} has no capture side for din", p.id, p.chip)),
            };
            board = board.with_audio_clock(din, true, port_clock(spec, p, din, true)?);
        }
        if let Some(dout) = p.dout {
            let after: Vec<Shared<dyn chips::audio::AudioChip + Send>> = spec.part.iter().enumerate().filter(|(_, q)| q.after.as_deref() == Some(p.id.as_str()) && q.hook.is_none())
                .map(|(j, q)| stages[j].clone().or_else(|| made[j].as_ref().and_then(|m| m.analog.clone())).ok_or_else(|| format!("{}: {} is no analog stage", q.id, q.chip))).collect::<Result<_, _>>()?;
            board = match &made[i] {
                Some(m) if m.audio_out.is_some() && after.is_empty() => board.with_audio_out_shared(dout, m.audio_out.clone().unwrap(), m.type_name),
                Some(Made { chip_out: Some(f), ptr, .. }) => {
                    let (s, name) = f(after);
                    let b = board.with_audio_out_shared(dout, s, name);
                    if p.loopback == Some(false) { b } else { b.chip_side_at(*ptr, false, dout) }
                }
                _ => return Err(format!("{}: {} has no playback side for dout", p.id, p.chip)),
            };
            board = board.with_audio_clock(dout, false, port_clock(spec, p, dout, false)?);
        }
        if let Some(a) = &p.after {
            let q = spec.part.iter().find(|q| &q.id == a).ok_or_else(|| format!("{}: after {a:?}: no such part", p.id))?;
            if q.dout.is_none() { return Err(format!("{}: after {a:?}, which plays no dout", p.id)); }
        }
    }
    for p in &spec.part {
        let Some(of) = p.echo_of.as_ref().filter(|_| !p.chip.is_empty()) else { continue };
        let din = p.din.ok_or_else(|| format!("{}: an echo reference needs din", p.id))?;
        let dout = spec.part.iter().find(|q| &q.id == of).and_then(|q| q.dout).ok_or_else(|| format!("{}: echo_of {of:?} plays no dout", p.id))?;
        let mask = p.echo_inputs.iter().try_fold(0u8, |m, &n| if (1..=8).contains(&n) { Ok(m | 1 << (n - 1)) } else { Err(format!("{}: echo input {n}", p.id)) })?;
        let resistors = p.echo_series.map_or(chips::audio::Line::DIVIDER, |s| (s as f32, p.echo_shunt.map_or(f32::INFINITY, |r| r as f32)));
        board = board.with_audio_reference(din, dout, mask, resistors);
    }
    if let Some(n) = spec.part.iter().find(|p| p.turns.is_some()).and_then(|p| p.turns) { board = board.with_display_turns(n); }
    if let Some(pin) = spec.speaker { board = board.with_speaker(pin); }
    for l in &spec.ladder { board = board.with_ladder(l.pin, l.idle_v); }
    for k in &spec.key {
        if k.active == Some(Level::High) || k.toggle || k.hook.is_some() || k.latch || k.keypad.is_some() { continue; }
        board = if let Some(e) = &k.expander {
            let j = spec.part.iter().position(|p| &p.id == e).and_then(|j| made[j].as_ref()?.expander.clone()).ok_or_else(|| format!("key {}: no expander {e:?}", k.id))?;
            let n = k.input.filter(|&n| n < j.lock().unwrap().pins()).ok_or_else(|| format!("key {}: `input` {:?}: no such pin of {e}", k.id, k.input))?;
            j.lock().unwrap().set_input(n, true);
            let e: Shared<dyn chips::io_expander::IoExpander> = j;
            board.keys.push(Key { id: &k.id, pin: NO_PIN, down: false, expander: Some((e, n)) });
            board
        } else if let Some(pad) = k.ladder { board.with_ladder_key(&k.id, pad, k.volts.ok_or_else(|| format!("key {}: no volts", k.id))?) }
        else if let Some(n) = k.touch_key { board.with_touch_key(&k.id, n) }
        else if let Some([clk, dt]) = k.encoder { board.with_encoder(&k.id, clk, dt) }
        else { board.with_key(&k.id, k.pin.ok_or_else(|| format!("key {}: no pin", k.id))?) };
    }
    // bus lines expander outputs drive, grouped by expander in the order the data first names it
    let mut by_expander: Vec<(usize, Vec<(u8, u8)>)> = Vec::new();
    for e in &spec.expander_line {
        let (part, pin) = e.from.split_once('.').and_then(|(p, n)| Some((p, n.strip_prefix('p')?.parse::<u8>().ok()?))).ok_or_else(|| format!("expander_line {}: from {:?}: part.pN", e.line, e.from))?;
        let j = spec.part.iter().position(|p| p.id == part).filter(|&j| made[j].as_ref().is_some_and(|m| m.expander.is_some())).ok_or_else(|| format!("expander_line {}: no expander {part:?}", e.line))?;
        if made[j].as_ref().and_then(|m| m.expander.as_ref()).is_some_and(|x| pin >= x.lock().unwrap().pins()) { return Err(format!("expander_line {}: {:?}: no such pin", e.line, e.from)); }
        if e.line < EXT_PIN { return Err(format!("expander_line {}: a line's number is 64 or more", e.line)); }
        match by_expander.iter_mut().find(|x| x.0 == j) { Some(x) => x.1.push((pin, e.line)), None => by_expander.push((j, vec![(pin, e.line)])) }
    }
    for (j, lines) in by_expander { board = board.with_expander_lines_shared(made[j].as_ref().unwrap().expander.clone().unwrap(), &lines); }
    for s in &spec.strip { board = board.with_strip(&s.id, s.pin, s.leds); }
    for (i, p) in spec.part.iter().enumerate() {
        let Some(c) = made[i].as_ref().and_then(|m| m.leds.clone()) else { continue };
        if let Some(id) = &p.strip { board = board.with_led_chip_shared(id, c); }
    }
    for k in held_keys.iter().filter(|k| !k.toggle) { if let Some(pin) = k.pin { if !spec.pull.iter().any(|p| p.pin == pin) { board = board.with_pull(pin, false); } } }
    for p in &spec.pull { board = board.with_pull(p.pin, p.level.high()); }
    for w in &spec.wire { board = board.with_wire(w); }
    if let Some(b) = &spec.battery { board = board.with_battery_divider(b.pin, b.ratio); }
    for (_, b) in i2c { board = board.with_i2c(b); }
    for (_, b) in spi { board = board.with_spi(b); }
    Ok(board.ready())
}

/// The clock pins a part on the I2S data line `pin` takes from its bus (`i2s`): a PDM microphone
/// (`registry::PDM_MICROPHONES`) its clock from the WS pin, any other part BCLK and WS. A part
/// on two buses (an XU316: one plays into it, it sends on the other) names one of them; the
/// other is the one that has the data line.
fn port_clock(spec: &WiringSpec, p: &PartSpec, pin: u8, input: bool) -> Result<crate::audio_clock::PortClock, String> {
    let Some(id) = &p.i2s else { return Ok(Default::default()) };
    let named = spec.bus.iter().find(|b| &b.id == id && b.kind == "i2s").ok_or_else(|| format!("{}: i2s {id:?}: no such I2S bus", p.id))?;
    let line = |b: &super::BusSpec| (if input { b.din } else { b.dout }) == Some(pin);
    let b = if line(named) { named } else { spec.bus.iter().find(|b| b.kind == "i2s" && line(b)).unwrap_or(named) };
    let pdm = registry::PDM_MICROPHONES.contains(&p.chip.as_str());
    Ok(crate::audio_clock::PortClock { ws: b.ws, bclk: if pdm { None } else { b.bclk }, pdm })
}
