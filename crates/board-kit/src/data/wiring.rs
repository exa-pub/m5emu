//! The generic `Wiring` of a board built from data: lines compiled from the data, read from
//! the SoC's pins and the outputs of the parts, turned into `Rails`, inputs, camera and
//! chip-select lines.
use super::{CurveSpec, Hook, Level, Line, LineSpec, LoadSpec, WiringSpec};
use crate::{Lines, Rails, Shared, Wiring, EXT_PIN};
use chips::io_expander::IoExpander;
use chips::power::{Out, PowerChip, PowerStatus};
use chips::{RealTimeClock, TouchPanel};

/// A named curve: a rail's voltage to a value 0..1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Curve {
    /// an LED driver: dark below `from_mv`, `floor` there, rising linearly to full at `to_mv`
    Knee { from_mv: f64, to_mv: f64, floor: f64 },
    /// a motor or lamp on the rail: 0 while off, else the voltage's share of `full_mv`, at
    /// least `min`
    Proportional { full_mv: f64, min: f64 },
}
impl Curve {
    pub fn parse(c: &CurveSpec) -> Result<Curve, String> {
        let need = |v: Option<f64>, n: &str| v.ok_or_else(|| format!("curve {}: needs {n}", c.name));
        match c.name.as_str() {
            "knee" => Ok(Curve::Knee { from_mv: need(c.from_mv, "from_mv")?, to_mv: need(c.to_mv, "to_mv")?, floor: need(c.floor, "floor")? }),
            "proportional" => Ok(Curve::Proportional { full_mv: need(c.full_mv, "full_mv")?, min: c.min.unwrap_or(0.0) }),
            other => Err(format!("unknown curve {other:?} (knee, proportional)")),
        }
    }
    pub fn at(self, mv: u32) -> f64 {
        match self {
            Curve::Knee { from_mv, to_mv, floor } => if (mv as f64) < from_mv { 0.0 } else { (floor + (1.0 - floor) * (mv as f64 - from_mv) / (to_mv - from_mv)).clamp(0.0, 1.0) },
            Curve::Proportional { full_mv, min } => if mv == 0 { 0.0 } else { (mv as f64 / full_mv).clamp(min, 1.0) },
        }
    }
}

/// Where a line comes from.
#[derive(Clone, Debug)]
enum Src {
    Gpio(u8),
    Const(bool),
    /// a power chip's output by name (part index)
    Power(usize, &'static str),
    /// a power chip is on
    On(usize),
    /// an IO expander's pin
    Exp(usize, u8),
    /// an IO expander's other output by name (`IoExpander::out`)
    ExpOut(usize, &'static str),
    /// a touch panel's, an expander's or a clock's interrupt (pulled low while asserted)
    Int(usize),
    /// an output of a chip that is no power chip (an LED driver's channel)
    Out(usize, &'static str),
    /// a key the wiring holds
    Key(usize),
    Hook(usize, &'static str),
    /// the display fitted has an IPS glass (`<display>.ips`; true with none)
    Ips,
    /// a named line, as it is
    Line(usize),
}

/// A compiled line.
#[derive(Clone, Debug)]
pub struct CLine {
    src: Option<Src>,
    all: Vec<CLine>,
    any: Vec<CLine>,
    /// the line counts only while this one is asserted (a dimmer behind an enable)
    gate: Option<Box<CLine>>,
    high: bool,
    pull: Option<bool>,
    min_mv: u32,
    curve: Option<Curve>,
    /// a reference to a named line with nothing of its own: the line itself
    alias: bool,
}

/// What lines can read: the parts by id with what they offer.
pub struct Parts<'a> {
    pub ids: Vec<&'a str>,
    pub power: Vec<Option<Shared<dyn PowerChip>>>,
    pub expander: Vec<Option<Shared<dyn IoExpander + Send>>>,
    pub touch: Vec<Option<Shared<dyn TouchPanel>>>,
    pub rtc: Vec<Option<Shared<dyn RealTimeClock>>>,
    /// part index → hook index
    pub hook: Vec<Option<usize>>,
    /// each hook's output names
    pub hook_outs: Vec<&'static [&'static str]>,
    /// the part has an interrupt output of its own (besides a touch panel's or expander's)
    pub int: Vec<bool>,
    /// the outputs of a part that is no power chip, by name
    pub outs: Vec<Option<&'static [&'static str]>>,
    /// the board's display, by part index
    pub display: Option<usize>,
}

/// Compiles lines against the parts and the named lines.
pub struct Compiler<'a> {
    pub spec: &'static WiringSpec,
    pub parts: &'a Parts<'a>,
    /// keys held by the wiring (active-high keys), by id
    pub keys: Vec<&'static str>,
    names: Vec<&'static str>,
}

impl<'a> Compiler<'a> {
    pub fn new(spec: &'static WiringSpec, parts: &'a Parts<'a>, keys: Vec<&'static str>) -> Self {
        Compiler { spec, parts, keys, names: spec.lines.keys().map(String::as_str).collect() }
    }
    pub fn names(&self) -> &[&'static str] { &self.names }
    fn part(&self, id: &str) -> Result<usize, String> { self.parts.ids.iter().position(|p| *p == id).ok_or_else(|| format!("no part {id:?}")) }
    fn source(&self, s: &'static str) -> Result<Src, String> {
        if let Some(i) = self.names.iter().position(|n| *n == s) { return Ok(Src::Line(i)); }
        if let Some(n) = s.strip_prefix("gpio") { return n.parse().map(Src::Gpio).map_err(|_| format!("bad pin {s:?}")); }
        match s { "high" => return Ok(Src::Const(true)), "low" => return Ok(Src::Const(false)), _ => {} }
        let (part, out) = s.split_once('.').ok_or_else(|| format!("{s:?} is neither a line, a pin nor part.output"))?;
        if part == "key" {
            return self.keys.iter().position(|k| *k == out).map(Src::Key).ok_or_else(|| format!("{s:?}: no key {out:?} the wiring holds (active = \"high\")"));
        }
        let i = self.part(part)?;
        if let Some(h) = self.parts.hook[i] {
            return if self.parts.hook_outs[h].contains(&out) { Ok(Src::Hook(h, out)) } else { Err(format!("{s:?}: the hook has no output {out:?}")) };
        }
        if out == "ips" && self.parts.display == Some(i) { return Ok(Src::Ips); }
        if out == "int" && (self.parts.touch[i].is_some() || self.parts.expander[i].is_some() || self.parts.rtc[i].is_some() || self.parts.int.get(i).copied().unwrap_or(false)) { return Ok(Src::Int(i)); }
        if let Some(n) = self.parts.outs.get(i).copied().flatten().and_then(|names| names.iter().find(|n| **n == out)) { return Ok(Src::Out(i, n)); }
        if let Some(p) = &self.parts.power[i] {
            if out == "on" { return Ok(Src::On(i)); }
            let chip = p.lock().unwrap();
            return chip.out_names().iter().find(|n| **n == out).map(|n| Src::Power(i, n)).ok_or_else(|| format!("{s:?}: {} has no output {out:?} (it has: {})", part, chip.out_names().join(", ")));
        }
        if let Some(e) = &self.parts.expander[i] {
            if let Some(n) = out.strip_prefix('p').and_then(|n| n.parse().ok()) {
                let pins = e.lock().unwrap().pins();
                return if n < pins { Ok(Src::Exp(i, n)) } else { Err(format!("{s:?}: {part} has pins p0 to p{}", pins - 1)) };
            }
            if let Some(n) = e.lock().unwrap().out_names().iter().find(|n| **n == out) { return Ok(Src::ExpOut(i, n)); }
        }
        Err(format!("{s:?}: part {part:?} has no output {out:?}"))
    }
    /// A line that is a source or a named line, as `Line::Name`.
    pub fn name_line(&self, s: &'static str) -> Result<CLine, String> {
        let src = self.source(s)?;
        Ok(CLine { alias: matches!(src, Src::Line(_)), src: Some(src), all: Vec::new(), any: Vec::new(), gate: None, high: true, pull: None, min_mv: 1, curve: None })
    }
    pub fn line(&self, l: &'static Line) -> Result<CLine, String> {
        let plain = |src| CLine { src: Some(src), all: Vec::new(), any: Vec::new(), gate: None, high: true, pull: None, min_mv: 1, curve: None, alias: false };
        match l {
            Line::Pin(p) => Ok(plain(Src::Gpio(*p))),
            Line::Name(s) => { let src = self.source(s)?; let alias = matches!(src, Src::Line(_)); Ok(CLine { alias, ..plain(src) }) }
            Line::Spec(s) => self.spec_line(s),
        }
    }
    fn spec_line(&self, s: &'static LineSpec) -> Result<CLine, String> {
        let src = s.from.as_deref().map(|f| self.source(f)).transpose()?;
        if src.is_some() == (!s.all.is_empty() || !s.any.is_empty()) { return Err("a line has `from` or else `all` / `any`".into()); }
        let all = s.all.iter().map(|l| self.line(l)).collect::<Result<_, _>>()?;
        let any = s.any.iter().map(|l| self.line(l)).collect::<Result<_, _>>()?;
        let alias = matches!(src, Some(Src::Line(_))) && s.active.is_none() && s.pull.is_none() && s.min_mv.is_none() && s.curve.is_none() && s.gate.is_none();
        let gate = s.gate.as_deref().map(|g| self.line(g).map(Box::new)).transpose()?;
        Ok(CLine { src, all, any, gate, high: s.active.is_none_or(Level::high), pull: s.pull.map(Level::high), min_mv: s.min_mv.unwrap_or(1),
                   curve: s.curve.as_ref().map(Curve::parse).transpose()?, alias })
    }
    /// The pin of an IO expander a line reads, when it reads nothing else.
    pub fn expander_pin(l: &CLine) -> Option<u8> {
        match l.src { Some(Src::Exp(_, n)) if l.all.is_empty() && l.any.is_empty() && l.gate.is_none() => Some(n), _ => None }
    }
    /// The SoC pin of a line that is nothing but that pin at `high` active.
    pub fn plain_pin(l: &CLine, high: bool) -> Option<u8> {
        match l.src { Some(Src::Gpio(p)) if l.high == high && l.pull.is_none() && l.all.is_empty() && l.curve.is_none() && l.gate.is_none() => Some(p), _ => None }
    }
}

/// The pins a line reads, as a mask, following named lines.
pub(crate) fn pins(l: &CLine, named: &[CLine], depth: usize) -> u64 {
    let mut m = match l.src { Some(Src::Gpio(p)) if p < 64 => 1u64 << p, Some(Src::Line(i)) if depth < 16 => pins(&named[i], named, depth + 1), _ => 0 };
    for c in l.all.iter().chain(&l.any).chain(l.gate.as_deref()) { m |= pins(c, named, depth + 1); }
    m
}

/// What a load term reads.
#[derive(Clone, Debug)]
enum Of { Backlight, Output(&'static str), Line(CLine) }

/// The wiring of a board built from data.
#[derive(emu_snap::Snap)]
pub struct DataWiring {
    #[snap(skip)] pub(crate) named: Vec<CLine>,
    #[snap(skip)] pub(crate) names: Vec<&'static str>,
    #[snap(skip)] pub(crate) power: Vec<Option<Shared<dyn PowerChip>>>,
    #[snap(skip)] pub(crate) expander: Vec<Option<Shared<dyn IoExpander + Send>>>,
    #[snap(skip)] pub(crate) touch: Vec<Option<Shared<dyn TouchPanel>>>,
    /// the parts' own interrupt outputs and other outputs (`Parts::int`, `Parts::outs`)
    #[snap(skip)] pub(crate) ints: Vec<Option<Box<dyn Fn() -> bool + Send>>>,
    #[snap(skip)] pub(crate) outs: Vec<Option<Box<dyn Fn(&str) -> Option<Out> + Send>>>,
    #[snap(skip)] pub(crate) rtc: Vec<Option<Shared<dyn RealTimeClock>>>,
    pub(crate) hooks: Vec<Box<dyn Hook>>,
    /// held keys of the wiring: (pin, held)
    pub(crate) held: Vec<(u8, bool)>,
    #[snap(skip)] pub(crate) key_ids: Vec<&'static str>,
    /// which of the held keys are switches each press moves
    #[snap(skip)] pub(crate) toggles: Vec<bool>,
    #[snap(skip)] pub(crate) hook_keys: Vec<(&'static str, usize)>,
    /// keys that work the cell's power latch only
    #[snap(skip)] pub(crate) latch: Vec<&'static str>,
    #[snap(skip)] pub(crate) rails: RailLines,
    #[snap(skip)] pub(crate) outputs: Vec<(&'static str, CLine)>,
    #[snap(skip)] pub(crate) enables: Vec<(Box<dyn Fn(bool) + Send>, CLine)>,
    #[snap(skip)] pub(crate) monitors: Vec<(Box<dyn Fn(usize, f64, f64, f64) + Send>, Vec<(usize, &'static str)>, f64)>,
    #[snap(skip)] pub(crate) inputs: Vec<(Target, CLine)>,
    #[snap(skip)] pub(crate) camera: Option<(Option<CLine>, Option<CLine>)>,
    #[snap(skip)] pub(crate) ext: Vec<(u8, CLine)>,
    /// the supplies of the parts on the SoC's UARTs, and the co-processor's enable where it is
    /// no plain SoC pin
    #[snap(skip)] pub(crate) uart_supply: Vec<CLine>,
    #[snap(skip)] pub(crate) coprocessor: Option<CLine>,
    /// the SoC's pins as `rails` last saw them, for the inputs, selects and camera lines that
    /// read SoC pins (the board asks `rails` first whenever a pin they read changes)
    #[snap(skip)] seen: std::sync::Mutex<Lines>,
    /// chips on I2C that answer only while supplied and out of reset: the gate the bus reads, their
    /// supply and reset
    #[snap(skip)] pub(crate) gates: Vec<(crate::PowerGate, Option<CLine>, Option<CLine>)>,
    /// touch panels whose INT a line drives (`int_from`)
    #[snap(skip)] pub(crate) touch_int: Vec<(Shared<dyn TouchPanel>, CLine)>,
    #[snap(skip)] load: Option<(f64, Vec<(Of, f64, Option<f64>, bool)>)>,
    #[snap(skip)] pub(crate) watched: u64,
    #[snap(skip)] forced: Vec<Option<bool>>,
    /// the hooks' inputs: (hook, input, line)
    #[snap(skip)] pub(crate) hook_inputs: Vec<(usize, &'static str, CLine)>,
    /// analog pads and the output that drives each
    #[snap(skip)] analog: Vec<(u8, CLine)>,
    /// keys of a keyboard controller's matrix: (key, the chip's key input, row, column)
    #[snap(skip)] pub(crate) keypad: Vec<(&'static str, std::sync::Arc<dyn Fn(u8, u8, bool) + Send + Sync>, u8, u8)>,
    /// the display fitted has an IPS glass, as `inputs` was last told
    #[snap(skip)] ips: std::sync::atomic::AtomicBool,
}

/// Where an input goes.
#[derive(Clone, Debug)]
pub enum Target { Pin(u8), Expander(usize, u8) }

/// The lines behind each member of `Rails`.
#[derive(Default)]
pub struct RailLines {
    pub powered: Option<CLine>,
    pub panel_power: Vec<CLine>,
    pub panel_reset: Vec<CLine>,
    pub card_power: Vec<CLine>,
    pub touch_reset: Vec<CLine>,
    pub audio_in: Vec<CLine>,
    pub audio_in_reset: Vec<CLine>,
    pub audio_out: Vec<CLine>,
    pub audio_out_reset: Vec<CLine>,
    pub audio_in_analog: Vec<CLine>,
    pub audio_out_analog: Vec<CLine>,
    pub backlight: Option<CLine>,
    /// the backlight while no line says: full with a display, none without
    pub backlight_default: f64,
}

impl DataWiring {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(c: &Compiler, hooks: Vec<Box<dyn Hook>>, held: Vec<(u8, bool)>, hook_keys: Vec<(&'static str, usize)>, latch: Vec<&'static str>, rails: RailLines,
                      enables: Vec<(Box<dyn Fn(bool) + Send>, CLine)>, monitors: Vec<(Box<dyn Fn(usize, f64, f64, f64) + Send>, Vec<(usize, &'static str)>, f64)>,
                      inputs: Vec<(Target, CLine)>, camera: Option<(Option<CLine>, Option<CLine>)>, ext: Vec<(u8, CLine)>) -> Result<Self, String> {
        let spec = c.spec;
        let named = spec.lines.values().map(|l| c.line(l)).collect::<Result<Vec<_>, _>>()?;
        let outputs = spec.outputs.iter().map(|o| {
            let i = c.names().iter().position(|n| n == o).ok_or_else(|| format!("output {o:?} is no line of [wiring.lines]"))?;
            Ok((c.names()[i], c.name_line(c.names()[i])?))
        }).collect::<Result<Vec<_>, String>>()?;
        let load = spec.load.as_ref().map(|l: &'static LoadSpec| -> Result<_, String> {
            let terms = l.terms.iter().map(|t| {
                let of = if t.of == "backlight" { Of::Backlight }
                    else if let Some(o) = spec.outputs.iter().find(|o| **o == t.of) { Of::Output(o) }
                    else { Of::Line(c.name_line(&t.of).map_err(|e| format!("load: {e}"))?) };
                Ok((of, t.ma, t.on_ma, t.ceil))
            }).collect::<Result<Vec<_>, String>>()?;
            Ok((l.base_ma, terms))
        }).transpose()?;
        let mut w = DataWiring { forced: vec![None; named.len()], names: c.names().to_vec(), named, power: c.parts.power.clone(), expander: c.parts.expander.clone(), touch: c.parts.touch.clone(),
                                 rtc: c.parts.rtc.clone(), ints: Vec::new(), outs: Vec::new(), hooks, held, key_ids: c.keys.clone(), toggles: Vec::new(), hook_keys, latch, rails, outputs, enables, monitors,
                                 inputs, camera, ext, uart_supply: Vec::new(), coprocessor: None, seen: Default::default(), touch_int: Vec::new(), gates: Vec::new(), load, watched: 0,
                                 hook_inputs: Vec::new(), analog: Vec::new(), keypad: Vec::new(), ips: std::sync::atomic::AtomicBool::new(true) };
        let mut lines: Vec<&CLine> = Vec::new();
        let r = &w.rails;
        lines.extend(r.powered.iter().chain(&r.panel_power).chain(&r.panel_reset).chain(&r.card_power).chain(&r.touch_reset).chain(&r.audio_in).chain(&r.audio_in_reset)
            .chain(&r.audio_out).chain(&r.audio_out_reset).chain(&r.audio_in_analog).chain(&r.audio_out_analog).chain(&r.backlight));
        lines.extend(w.outputs.iter().map(|o| &o.1));
        lines.extend(w.enables.iter().map(|e| &e.1));
        lines.extend(w.inputs.iter().map(|i| &i.1));
        lines.extend(w.ext.iter().map(|e| &e.1));
        if let Some((_, terms)) = &w.load { lines.extend(terms.iter().filter_map(|t| if let Of::Line(l) = &t.0 { Some(l) } else { None })); }
        if let Some((a, b)) = &w.camera { lines.extend(a.iter().chain(b)); }
        w.watched = lines.iter().fold(0, |m, l| m | pins(l, &w.named, 0)) ;
        Ok(w)
    }
    /// The parts' own interrupts and outputs, the UART parts' supplies and the co-processor's
    /// enable, which the board's other lines do not need.
    pub(crate) fn with_parts(mut self, ints: Vec<Option<Box<dyn Fn() -> bool + Send>>>, outs: Vec<Option<Box<dyn Fn(&str) -> Option<Out> + Send>>>,
                             uart_supply: Vec<CLine>, coprocessor: Option<CLine>, touch_int: Vec<(Shared<dyn TouchPanel>, CLine)>, gates: Vec<(crate::PowerGate, Option<CLine>, Option<CLine>)>) -> Self {
        self.watched |= uart_supply.iter().chain(&coprocessor).chain(touch_int.iter().map(|t| &t.1)).chain(gates.iter().flat_map(|g| g.1.iter().chain(&g.2))).fold(0, |m, l| m | pins(l, &self.named, 0));
        (self.ints, self.outs, self.uart_supply, self.coprocessor, self.touch_int, self.gates) = (ints, outs, uart_supply, coprocessor, touch_int, gates);
        self
    }
    /// The analog pads chips of the board drive.
    pub(crate) fn with_analog(mut self, analog: Vec<(u8, CLine)>) -> Self { self.analog = analog; self }
    fn seen(&self) -> Lines { self.seen.lock().unwrap().clone() }
    /// The hooks' inputs and the keys of keyboard controllers.
    pub(crate) fn with_hooks(mut self, hook_inputs: Vec<(usize, &'static str, CLine)>, keypad: Vec<(&'static str, std::sync::Arc<dyn Fn(u8, u8, bool) + Send + Sync>, u8, u8)>) -> Self {
        self.watched |= hook_inputs.iter().fold(0, |m, h| m | pins(&h.2, &self.named, 0));
        (self.hook_inputs, self.keypad) = (hook_inputs, keypad);
        self
    }

    fn out(&self, src: &Src) -> Option<Out> {
        match *src {
            Src::Power(i, n) => self.power[i].as_ref()?.lock().unwrap().out(n),
            Src::On(i) => Some(Out::Level(Some(self.power[i].as_ref()?.lock().unwrap().powered()))),
            Src::Exp(i, n) => Some(Out::Level(self.expander[i].as_ref()?.lock().unwrap().output(n))),
            Src::ExpOut(i, n) => self.expander[i].as_ref()?.lock().unwrap().out(n),
            Src::Int(i) => {
                let low = match (&self.touch[i], &self.expander[i], &self.rtc[i]) {
                    (Some(t), _, _) => t.lock().unwrap().int_low(),
                    (_, Some(e), _) => e.lock().unwrap().int_low(),
                    (_, _, Some(r)) => r.lock().unwrap().int_low(),
                    _ => self.ints.get(i).and_then(Option::as_ref).is_some_and(|f| f()),
                };
                Some(Out::Level(if low { Some(false) } else { None }))
            }
            Src::Out(i, n) => self.outs.get(i)?.as_ref()?(n),
            Src::Hook(h, n) => self.hooks[h].out(n),
            Src::Key(k) => Some(Out::Level(Some(self.held[k].1))),
            Src::Ips => Some(Out::Level(Some(self.ips.load(std::sync::atomic::Ordering::Relaxed)))),
            Src::Const(b) => Some(Out::Level(Some(b))),
            Src::Gpio(_) | Src::Line(_) => None,
        }
    }
    /// The line's level: what it is driven to (a pin carrying PWM, the level it has most of the
    /// period: `Lines::level`), else its pull; `None` while it floats.
    pub fn level(&self, l: &CLine, lines: &Lines) -> Option<bool> {
        if !l.all.is_empty() { return Some(l.all.iter().all(|c| self.asserted(c, lines))); }
        if !l.any.is_empty() { return Some(l.any.iter().any(|c| self.asserted(c, lines))); }
        match l.src.as_ref()? {
            Src::Gpio(p) => lines.level(*p).or(l.pull),
            Src::Line(i) => Some(self.asserted_named(*i, lines)),
            src => match self.out(src)? {
                Out::Mv(mv) => Some(mv >= l.min_mv),
                Out::Level(level) => level.or(l.pull),
                Out::LowShare(x) => Some(x < 0.5),
                Out::Duty(x) => Some(x > 0.5),
            },
        }
    }
    pub fn asserted(&self, l: &CLine, lines: &Lines) -> bool {
        if let Some(g) = &l.gate { if !self.asserted(g, lines) { return false; } }
        if l.alias { if let Some(Src::Line(i)) = l.src { return self.asserted_named(i, lines); } }
        self.level(l, lines) == Some(l.high)
    }
    fn asserted_named(&self, i: usize, lines: &Lines) -> bool { self.forced[i].unwrap_or_else(|| self.asserted(&self.named[i], lines)) }
    /// The line's value 0..1: a pin's PWM average, a rail through its curve, else asserted; 0
    /// while its `gate` is not asserted.
    pub fn value(&self, l: &CLine, lines: &Lines) -> f64 {
        if let Some(g) = &l.gate { if !self.asserted(g, lines) { return 0.0; } }
        if !l.all.is_empty() || !l.any.is_empty() { return self.asserted(l, lines) as u8 as f64; }
        match l.src.as_ref() {
            Some(Src::Line(i)) if l.alias => match self.forced[*i] { Some(a) => a as u8 as f64, None => self.value(&self.named[*i], lines) },
            Some(Src::Gpio(p)) => { let avg = lines.average(*p, l.pull.map_or(0.0, |h| h as u8 as f64)); if l.high { avg } else { 1.0 - avg } }
            Some(src) => match (self.out(src), l.curve) {
                (Some(Out::Mv(mv)), Some(c)) if l.high => c.at(mv),
                (Some(Out::LowShare(x)), _) => if l.high { 1.0 - x } else { x },
                (Some(Out::Duty(x)), _) => if l.high { x } else { 1.0 - x },
                _ => self.asserted(l, lines) as u8 as f64,
            },
            None => 0.0,
        }
    }
}

fn output(r: &Rails, name: &str) -> f64 { r.outputs.iter().find(|o| o.0 == name).map_or(0.0, |o| o.1) }

/// A power chip's measuring point: `battery` (the cell: its voltage, the current into it) or
/// `input` (the 5 V input: 5 V and what flows in while it is present).
pub fn measure(st: &PowerStatus, point: &str) -> (f64, f64) {
    match point {
        "battery" => (st.battery_mv, st.charge_ma - st.discharge_ma),
        _ => (if st.usb || st.bus5v { 5000.0 } else { 0.0 }, if st.usb || st.bus5v { st.load_ma + st.charge_ma } else { 0.0 }),
    }
}

impl Wiring for DataWiring {
    fn rails(&self, lines: &Lines) -> Rails {
        *self.seen.lock().unwrap() = lines.clone();
        for (h, name, l) in &self.hook_inputs { self.hooks[*h].input(name, self.asserted(l, lines)); }
        for (enable, l) in &self.enables { enable(self.asserted(l, lines)); }
        for (t, l) in &self.touch_int { t.lock().unwrap().int_driven(self.level(l, lines)); }
        for (g, supply, reset) in &self.gates {
            let on = supply.as_ref().is_none_or(|l| self.asserted(l, lines)) && !reset.as_ref().is_some_and(|l| self.asserted(l, lines));
            g.store(on, std::sync::atomic::Ordering::Relaxed);
        }
        let r = &self.rails;
        let all = |ls: &[CLine]| ls.iter().all(|l| self.asserted(l, lines));
        let none = |ls: &[CLine]| !ls.iter().any(|l| self.asserted(l, lines));
        Rails {
            powered: r.powered.as_ref().is_none_or(|l| self.asserted(l, lines)),
            panel_power: all(&r.panel_power),
            panel_reset: !none(&r.panel_reset),
            card_power: all(&r.card_power),
            touch_reset: !none(&r.touch_reset),
            audio_in_power: all(&r.audio_in) && none(&r.audio_in_reset),
            audio_out_power: all(&r.audio_out) && none(&r.audio_out_reset),
            audio_in_analog: all(&r.audio_in_analog),
            audio_out_analog: all(&r.audio_out_analog),
            backlight: r.backlight.as_ref().map_or(r.backlight_default, |l| self.value(l, lines)),
            outputs: self.outputs.iter().map(|(n, l)| (*n, self.value(l, lines))).collect(),
        }
    }
    fn load_ma(&self, r: &Rails) -> f64 {
        let Some((base, terms)) = &self.load else { return 70.0 + 85.0 * r.backlight };
        // a term that reads SoC pins reads them as `rails` last saw them
        let idle = self.seen();
        terms.iter().fold(*base, |sum, (of, ma, on, ceil)| {
            let v = match of { Of::Backlight => r.backlight, Of::Output(n) => output(r, n), Of::Line(l) => self.value(l, &idle) };
            let v = if *ceil { v.ceil() } else { v };
            sum + match on { Some(on) => if v > 0.0 { on + ma * v } else { 0.0 }, None => v * ma }
        })
    }
    fn advance(&mut self, now: u64, _rails: &Rails) {
        for (set, points, mohm) in &self.monitors {
            for (n, (part, point)) in points.iter().enumerate() {
                let Some(p) = &self.power[*part] else { continue };
                let st = p.lock().unwrap().status();
                let (mv, ma) = measure(&st, point);
                set(n, mv, ma, *mohm);
            }
        }
        for h in &mut self.hooks { h.advance(now); }
    }
    fn watched_pins(&self) -> u64 { self.watched }
    fn inputs(&self, _: &Rails, panel: Option<&chips::display::PanelSpec>) -> Vec<(u8, bool)> {
        self.ips.store(panel.is_none_or(|p| p.ips), std::sync::atomic::Ordering::Relaxed);
        let seen = self.seen();
        let mut v = Vec::new();
        // an expander's inputs first: a SoC pin may read the interrupt they raise
        let (expanders, pins): (Vec<_>, Vec<_>) = self.inputs.iter().partition(|i| matches!(i.0, Target::Expander(..)));
        for (to, l) in expanders.into_iter().chain(pins) {
            // the target is high while the line is asserted
            let level = self.level(l, &seen).map(|v| v == l.high);
            match *to {
                Target::Pin(p) => if let Some(level) = level { v.push((p, level)) },
                Target::Expander(i, n) => if let Some(e) = &self.expander[i] { e.lock().unwrap().set_input(n, level.unwrap_or(true)) },
            }
        }
        // a key drives its pin high while it is held and nothing when it is not (its pull-down is the
        // board's); a slide switch has the pin on one side or the other
        v.extend(self.held.iter().enumerate().filter(|(i, h)| h.0 != crate::NO_PIN && (h.1 || self.toggles.get(*i).copied().unwrap_or(false))).map(|(_, h)| *h));
        v
    }
    fn camera_lines(&self, _: &Rails) -> Option<(bool, bool)> {
        let (pwdn, reset) = self.camera.as_ref()?;
        let seen = self.seen();
        Some((pwdn.as_ref().is_some_and(|l| self.asserted(l, &seen)), reset.as_ref().is_some_and(|l| self.asserted(l, &seen))))
    }
    fn key(&mut self, id: &str, down: bool) -> bool {
        if let Some(k) = self.key_ids.iter().position(|k| *k == id) {
            if self.toggles.get(k).copied().unwrap_or(false) { if down { self.held[k].1 = !self.held[k].1; } } else { self.held[k].1 = down; }
            return true;
        }
        if self.latch.contains(&id) { return true; }
        if let Some((_, f, row, col)) = self.keypad.iter().find(|k| k.0 == id) { f(*row, *col, down); return true; }
        match self.hook_keys.iter().find(|k| k.0 == id) { Some(&(_, h)) => self.hooks[h].key(id, down), None => false }
    }
    fn analog(&self) -> Vec<(u8, f32)> {
        self.analog.iter().filter_map(|(pin, l)| match self.out(l.src.as_ref()?)? { Out::Mv(mv) => Some((*pin, mv as f32 / 1000.0)), _ => None }).collect()
    }
    fn ext_lines(&self) -> Vec<(u8, bool)> {
        let seen = self.seen();
        self.ext.iter().map(|(n, l)| (*n, self.level(l, &seen).unwrap_or(true))).collect()
    }
    fn uart_power(&self, _: &Rails) -> bool { let seen = self.seen(); self.uart_supply.iter().all(|l| self.asserted(l, &seen)) }
    fn coprocessor_enable(&self) -> bool { let seen = self.seen(); self.coprocessor.as_ref().is_none_or(|l| self.asserted(l, &seen)) }
    fn force_line(&mut self, name: &str, asserted: Option<bool>) -> bool {
        match self.names.iter().position(|n| *n == name) { Some(i) => { self.forced[i] = asserted; true } None => false }
    }
}

/// The first number of a line a part drives in place of a SoC pin (`Wiring::ext_lines`).
pub const FIRST_EXT: u8 = EXT_PIN;
