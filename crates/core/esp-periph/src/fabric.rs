//! The signals between peripherals and pads: what a peripheral puts on its GPIO matrix output
//! reaches the pads routed to it, and an edge on a pad reaches the peripherals whose input is
//! routed from it, at its own time. A pad belongs to one output signal and may feed any number of
//! inputs, its own peripheral's among them, which is how firmware loops a signal back.
//!
//! A SoC lists its peripherals (`Part`: their output and input signals) in the same order at every
//! call; it calls `settle` after device time and after a register write that may have moved a level, and
//! `reroute` before it when the matrix, a pad's interrupt or what a peripheral needs changed.
//!
//! Edges cost nothing while nobody looks: a source reports the edges of an output, and names
//! them in its deadline, only while a sink or a GPIO interrupt follows it. Everything else asks
//! for the level at the moment it reads the pad. Peripherals that are no `Part` leave their
//! pads at the GPIO output register's level, as before.
use crate::gpio::{Gpio, MAX_PINS};

/// The most edges a source reports of one step of time: of a signal faster than that the oldest are
/// dropped, in whole periods. (Device time comes in steps far shorter than this many edges of any
/// signal a sink can follow; only a chip on a clock of a few kHz takes longer ones.)
pub const MAX_EDGES: usize = 1 << 16;
/// How long a source may keep edges somebody waits for, in picoseconds: they carry their own times,
/// so what is lost is only that an interrupt they raise comes up to this much later, and a signal
/// of tens of MHz does not cut device time into steps of a few cycles.
pub const HOLD_PS: u64 = 1_000_000;

/// A level change of a source's output `out`, `ago_ps` picoseconds before the end of the time
/// the source was last given.
#[derive(Clone, Copy, Debug, PartialEq, Eq, emu_snap::Snap)]
pub struct Edge { pub ago_ps: u64, pub out: u32, pub level: bool }

/// When an input changed: the bus cycle, and how long before the time the sinks were given last.
#[derive(Clone, Copy, Debug)]
pub struct When { pub at: u64, pub ago_ps: u64 }

/// A peripheral on the GPIO matrix. The first three functions are for one whose outputs drive
/// pads (a source), the others for one that acts on edges of its inputs (a sink).
pub trait PadDevice {
    /// The level of output `out` now.
    fn level(&self, _out: u32) -> bool { false }
    /// Report the edges of output `out` from now on (`Some(n)`: the follower needs to act on the
    /// n-th next edge at the earliest, so the deadline may lie there), or no longer (`None`).
    fn follow(&mut self, _out: u32, _every: Option<u32>) {}
    /// The edges of the followed outputs since the last call, in the order of their time.
    fn edges(&mut self) -> Option<&mut Vec<Edge>> { None }
    /// Input `n` went to `level`.
    fn input(&mut self, _n: u32, _level: bool, _when: When) {}
    /// How many edges on input `n` can pass before one could raise an interrupt or change an
    /// output; `None` while the input is not looked at.
    fn needs(&self, _n: u32) -> Option<u32> { None }
    /// Every edge up to bus cycle `now` has been given.
    fn advance(&mut self, _now: u64) {}
}

/// A peripheral as a SoC mounts it.
pub struct Part<'a> {
    /// the matrix output signal of its output 0, and how many outputs it has
    pub outputs: (u32, u32),
    /// its inputs: (first matrix input signal, count, the peripheral's number for the first)
    pub inputs: &'a [(u32, u32, u32)],
    pub device: &'a mut dyn PadDevice,
}

/// A steady square wave for the clock outputs of a peripheral whose model does not follow every
/// cycle: low from the moment it starts, half a period each level.
#[derive(Clone, Copy, Default, emu_snap::Snap)]
pub struct Clock {
    /// half a period in picoseconds, 0 while it stands still
    half_ps: u64,
    /// time into the present level, and the level
    into_ps: u64, pub level: bool,
    /// its edges are reported, `every` at least before one matters
    every: u32,
}
impl Clock {
    pub fn set_hz(&mut self, hz: f64) {
        let half = if hz > 0.0 { (5e11 / hz).max(1.0) as u64 } else { 0 };
        if half == self.half_ps { return; }
        if self.half_ps == 0 || half == 0 { self.into_ps = 0; self.level = false; } else { self.into_ps = self.into_ps.min(half - 1); }
        self.half_ps = half;
    }
    pub fn follow(&mut self, every: Option<u32>) { self.every = every.unwrap_or(0); }
    pub fn followed(&self) -> bool { self.every != 0 && self.half_ps != 0 }
    /// `ps` pass: the edges go to `edges` as output `out`'s while it is followed.
    pub fn advance(&mut self, ps: u64, out: u32, edges: &mut Vec<Edge>) {
        if self.half_ps == 0 { return; }
        let total = self.into_ps + ps;
        let flips = total / self.half_ps;
        self.into_ps = total % self.half_ps;
        if self.every != 0 {
            let max = MAX_EDGES as u64;
            for k in (0..if flips > max { max - (flips & 1) } else { flips }).rev() { self.level = !self.level; edges.push(Edge { ago_ps: self.into_ps + k * self.half_ps, out, level: self.level }); }
        } else { self.level ^= flips % 2 == 1; }
    }
    /// Time until an edge a follower has to act on.
    pub fn until_ps(&self) -> Option<u64> { self.followed().then(|| self.half_ps - self.into_ps + (self.every as u64 - 1) * self.half_ps).map(|ps| ps.max(HOLD_PS)) }
}

/// The clock outputs of a peripheral (`Clock`), output n the n-th. Time is only counted until
/// somebody looks.
#[derive(emu_snap::Snap)]
pub struct Clocks { clocks: Vec<Clock>, edges: Vec<Edge>,
    /// bus cycles per second, and those the clocks have not been given yet
    hz: u64, lag: u64 }
impl Clocks {
    pub fn new(outputs: usize, hz: u64) -> Self { Clocks { clocks: vec![Clock::default(); outputs], edges: Vec::new(), hz, lag: 0 } }
    fn lag_ps(&self) -> u64 { (self.lag as u128 * 1_000_000_000_000 / self.hz as u128) as u64 }
    fn catch_up(&mut self) {
        let ps = self.lag_ps();
        self.lag = 0;
        for (out, c) in self.clocks.iter_mut().enumerate() { c.advance(ps, out as u32, &mut self.edges); }
    }
    pub fn set_hz(&mut self, out: usize, hz: f64) { if self.lag != 0 { self.catch_up(); } self.clocks[out].set_hz(hz); }
    pub fn tick(&mut self, cycles: u64) {
        self.lag += cycles;
        if self.clocks.iter().any(Clock::followed) { self.catch_up(); }
    }
    pub fn until_ps(&self) -> Option<u64> { self.clocks.iter().filter_map(Clock::until_ps).min() }
}
impl PadDevice for Clocks {
    fn level(&self, out: u32) -> bool {
        let mut c = self.clocks[out as usize];
        if self.lag != 0 { c.follow(None); c.advance(self.lag_ps(), out, &mut Vec::new()); }
        c.level
    }
    fn follow(&mut self, out: u32, every: Option<u32>) { if self.lag != 0 { self.catch_up(); } self.clocks[out as usize].follow(every); }
    fn edges(&mut self) -> Option<&mut Vec<Edge>> { Some(&mut self.edges) }
}

/// What an input signal of a sink is connected to.
#[derive(Clone, Copy, emu_snap::Snap)]
struct Listener { sink: u8, input: u8, signal: u16, invert: bool, level: bool }

#[derive(emu_snap::Snap)]
pub struct Fabric {
    /// bus cycles per second, for the times of the edges
    hz: u64,
    /// matrix signals the matrix passes from input to output (`SIG_IN_FUNCn_IDX`): first, count
    through: (u32, u32),
    /// the routes are out of date
    pub dirty: bool,
    /// pads a source drives: (pad, source, output, inverted)
    drivers: Vec<(u8, u8, u8, bool)>,
    /// pads driven by a passed-through input signal: (pad, signal, inverted)
    passed: Vec<(u8, u16, bool)>,
    /// inputs somebody looks at, with the pad they come from (0xff: a constant)
    listeners: Vec<(u8, Listener)>,
    /// outputs followed: (source, output)
    followed: Vec<(u8, u8)>,
}

impl Fabric {
    /// `hz`: bus cycles per second; `through`: the signals the matrix passes through.
    pub fn new(hz: u64, through: (u32, u32)) -> Self {
        Fabric { hz, through, dirty: true, drivers: Vec::new(), passed: Vec::new(), listeners: Vec::new(), followed: Vec::new() }
    }
    /// Whether somebody looks at a signal: a sink's input, an interrupt of a pad, a pad that passes
    /// one on. Then the signals are settled as time passes; else only before a pad is read
    /// (`active`).
    pub fn watched(&self) -> bool { self.dirty || !self.listeners.is_empty() || !self.passed.is_empty() || !self.followed.is_empty() }
    /// Whether anything is routed that `settle` would have to look at.
    pub fn active(&self) -> bool { self.dirty || !self.drivers.is_empty() || !self.passed.is_empty() || !self.listeners.is_empty() }

    /// Read the matrix again: which pads the sources drive, which inputs the sinks look at, and
    /// which outputs therefore have to be followed edge by edge. An input whose level is another
    /// than before sees an edge now, as it does on the chip.
    pub fn reroute(&mut self, gpio: &mut Gpio, parts: &mut [Part], now: u64) {
        self.dirty = false;
        let mask = gpio.output_signal_mask();
        self.drivers.clear();
        self.passed.clear();
        for pin in 0..gpio.pins() as usize {
            let sel = gpio.func_out_sel[pin];
            let (signal, invert) = (sel & mask, sel & (mask + 1) != 0);
            if let Some((s, src)) = parts.iter().enumerate().find(|(_, s)| (s.outputs.0..s.outputs.0 + s.outputs.1).contains(&signal)) {
                self.drivers.push((pin as u8, s as u8, (signal - src.outputs.0) as u8, invert));
            } else if (self.through.0..self.through.0 + self.through.1).contains(&signal) {
                self.passed.push((pin as u8, signal as u16, invert));
            }
        }
        let old = std::mem::take(&mut self.listeners);
        for (k, sink) in parts.iter().enumerate() {
            for &(signal, count, first) in sink.inputs {
                for i in 0..count {
                    if sink.device.needs(first + i).is_none() { continue; }
                    let Some((pin, invert)) = gpio.input_route(signal + i) else { continue };
                    let was = old.iter().find(|(_, l)| l.signal as u32 == signal + i).is_some_and(|(_, l)| l.level);
                    self.listeners.push((pin, Listener { sink: k as u8, input: (first + i) as u8, signal: (signal + i) as u16, invert, level: was }));
                }
            }
        }
        // an input nobody routes any more is low
        for (_, l) in old.iter().filter(|(_, l)| l.level && !self.listeners.iter().any(|(_, n)| n.signal == l.signal)) {
            parts[l.sink as usize].device.input(l.input as u32, false, When { at: now, ago_ps: 0 });
        }
        self.follow(gpio, parts);
        let through = self.passed.iter().filter_map(|&(_, signal, _)| gpio.input_route(signal as u32)).map(|(p, _)| p);
        let record = self.listeners.iter().map(|l| l.0).chain(through).filter(|&p| (p as usize) < MAX_PINS).fold(0, |m, p| m | 1 << p);
        gpio.record_pads(record);
        self.drivers.sort_unstable_by_key(|d| (d.1, d.2));
        // the levels first, so that a pad changes hands without a glitch
        for &(pin, s, out, invert) in &self.drivers { gpio.set_signal_level(pin, parts[s as usize].device.level(out as u32) ^ invert); }
        gpio.set_signal_pads(self.drivers.iter().map(|d| d.0).chain(self.passed.iter().map(|p| p.0)).fold(0u64, |m, p| m | 1 << p));
        for _ in 0..self.passed.len() {
            for &(pin, signal, invert) in &self.passed { gpio.set_signal_level(pin, gpio.input_level(signal as u32).unwrap_or(false) ^ invert); }
        }
        gpio.input_changes.clear();
        for i in 0..self.listeners.len() { self.show(i, gpio.input_level(self.listeners[i].1.signal as u32).unwrap_or(false), parts, When { at: now, ago_ps: 0 }); }
    }

    /// Which outputs have to report their edges, and how often somebody has to act on one.
    fn follow(&mut self, gpio: &Gpio, parts: &mut [Part]) {
        let mut need: Vec<(u8, u8, u32)> = Vec::new();
        for &(pin, s, out, _) in &self.drivers {
            let mut every = self.pad_needs(pin, gpio, parts);
            // through a passed signal the pad may be looked at on another pad
            for &(other, signal, _) in &self.passed {
                if gpio.input_route(signal as u32).is_some_and(|(p, _)| p < MAX_PINS as u8 && gpio.wired(pin) & 1 << p != 0) { every = least(every, self.pad_needs(other, gpio, parts)); }
            }
            let Some(every) = every else { continue };
            match need.iter_mut().find(|n| (n.0, n.1) == (s, out)) { Some(n) => n.2 = n.2.min(every), None => need.push((s, out, every)) }
        }
        for &(s, out) in &self.followed { if !need.iter().any(|n| (n.0, n.1) == (s, out)) { parts[s as usize].device.follow(out as u32, None); } }
        for &(s, out, every) in &need { parts[s as usize].device.follow(out as u32, Some(every.max(1))); }
        self.followed = need.iter().map(|n| (n.0, n.1)).collect();
    }
    fn pad_needs(&self, pin: u8, gpio: &Gpio, parts: &[Part]) -> Option<u32> {
        let pads = gpio.wired(pin);
        let interrupt = (gpio.int_ena_pins & pads != 0).then_some(1);
        self.listeners.iter().filter(|l| l.0 < MAX_PINS as u8 && pads & 1 << l.0 != 0).fold(interrupt, |every, (_, l)| least(every, parts[l.sink as usize].device.needs(l.input as u32)))
    }

    /// Show listener `i` a level of its input, if it is another than before.
    fn show(&mut self, i: usize, level: bool, parts: &mut [Part], when: When) {
        let (_, l) = &mut self.listeners[i];
        if level == l.level { return; }
        l.level = level;
        parts[l.sink as usize].device.input(l.input as u32, level, when);
    }
    /// Take the pads' level changes to the inputs routed from them, and through the matrix.
    fn spread(&mut self, gpio: &mut Gpio, parts: &mut [Part], when: When) {
        // each pass-through adds a round; a loop of them ends with the count
        for _ in 0..=self.passed.len() {
            if gpio.input_changes.is_empty() { return; }
            let mut changes = std::mem::take(&mut gpio.input_changes);
            for (pin, level) in changes.drain(..) {
                for i in 0..self.listeners.len() { if self.listeners[i].0 == pin { self.show(i, level ^ self.listeners[i].1.invert, parts, when); } }
                for &(to, signal, invert) in &self.passed {
                    if let Some((from, inverted)) = gpio.input_route(signal as u32) { if from == pin { gpio.set_signal_level(to, level ^ inverted ^ invert); } }
                }
            }
            if gpio.input_changes.is_empty() { gpio.input_changes = changes; }
        }
        gpio.input_changes.clear();
    }
    /// Bring every pad a source drives to its level now.
    fn levels(&mut self, gpio: &mut Gpio, parts: &mut [Part], now: u64) {
        for &(pin, s, out, invert) in &self.drivers { gpio.set_signal_level(pin, parts[s as usize].device.level(out as u32) ^ invert); }
        self.spread(gpio, parts, When { at: now, ago_ps: 0 });
    }

    /// Deliver what happened up to bus cycle `now`: the pads' own changes (software, the board),
    /// then the edges the sources report, each at its time.
    pub fn settle(&mut self, gpio: &mut Gpio, parts: &mut [Part], now: u64) {
        if self.dirty { self.reroute(gpio, parts, now); }
        self.spread(gpio, parts, When { at: now, ago_ps: 0 });
        let mut edges: Vec<(u64, u8, Edge)> = Vec::new();
        for &(s, _) in &self.followed {
            if let Some(list) = parts[s as usize].device.edges() { edges.extend(list.drain(..).map(|e| (e.ago_ps, s, e))); }
        }
        edges.sort_by_key(|e| std::cmp::Reverse(e.0));       // stable: each source's own order stays
        let any = !edges.is_empty();
        for (ago_ps, s, e) in edges {
            let when = When { at: now.saturating_sub((ago_ps as u128 * self.hz as u128 / 1_000_000_000_000) as u64), ago_ps };
            // (the drivers are sorted by output)
            let first = self.drivers.partition_point(|&(_, source, out, _)| (source, out as u32) < (s, e.out));
            for &(pin, _, _, invert) in self.drivers[first..].iter().take_while(|d| (d.1, d.2 as u32) == (s, e.out)) { gpio.set_signal_level(pin, e.level ^ invert); }
            if !gpio.input_changes.is_empty() { self.spread(gpio, parts, when); }
        }
        self.levels(gpio, parts, now);
        for s in parts.iter_mut() { s.device.advance(now); }
        if any { self.follow(gpio, parts); }
    }
}

fn least(a: Option<u32>, b: Option<u32>) -> Option<u32> { match (a, b) { (Some(a), Some(b)) => Some(a.min(b)), (a, b) => a.or(b) } }

#[cfg(test)]
mod tests {
    use super::*;
    #[derive(Default)]
    struct Wave { level: bool, edges: Vec<Edge>, followed: Option<u32> }
    impl PadDevice for Wave {
        fn level(&self, _: u32) -> bool { self.level }
        fn follow(&mut self, _: u32, every: Option<u32>) { self.followed = every; }
        fn edges(&mut self) -> Option<&mut Vec<Edge>> { Some(&mut self.edges) }
    }
    #[derive(Default)]
    struct Log { seen: Vec<(u32, bool, u64)>, needs: Option<u32> }
    impl PadDevice for Log {
        fn input(&mut self, n: u32, level: bool, when: When) { self.seen.push((n, level, when.at)); }
        fn needs(&self, _: u32) -> Option<u32> { self.needs }
    }

    #[test]
    fn a_signal_looped_back_through_its_pad_reaches_the_input_at_its_time() {
        let (mut f, mut g, mut w, mut l) = (Fabric::new(240_000_000, (224, 5)), Gpio::new(), Wave::default(), Log { needs: Some(7), ..Default::default() });
        g.write(0x554 + 4 * 4, 71);                              // pad 4 carries output signal 71
        g.write(0x154 + 4 * 39, 0x80 | 4);                       // and feeds input signal 39
        g.write(0x554 + 4 * 5, 225);                             // pad 5 carries what comes in on signal 225,
        g.write(0x154 + 4 * 225, 0x80 | 0x40 | 4);               // pad 4 inverted
        g.write(0x154 + 4 * 41, 0x80 | 5);
        w.level = true;
        let inputs = [(39, 4, 10)];
        let mut run = |w: &mut Wave, l: &mut Log, g: &mut Gpio, now| f.settle(g, &mut [Part { outputs: (70, 2), inputs: &[], device: w }, Part { outputs: (0, 0), inputs: &inputs, device: l }], now);
        run(&mut w, &mut l, &mut g, 1000);
        assert_eq!((w.followed, g.level(4), g.level(5)), (Some(7), true, false));
        assert_eq!(l.seen, [(10, true, 1000)]);
        l.seen.clear();
        // 1 us and 0.5 us ago: 240 and 120 cycles
        w.edges = vec![Edge { ago_ps: 1_000_000, out: 1, level: false }, Edge { ago_ps: 500_000, out: 1, level: true }];
        run(&mut w, &mut l, &mut g, 2000);
        assert_eq!(l.seen, [(10, false, 1760), (12, true, 1760), (10, true, 1880), (12, false, 1880)]);
        assert!(w.edges.is_empty());
    }

    #[test]
    fn a_clock_reports_its_edges_and_skips_what_nobody_acts_on() {
        let (mut c, mut e) = (Clock::default(), Vec::new());
        c.set_hz(1e6);
        c.follow(Some(4));
        assert_eq!(c.until_ps(), Some(4 * 500_000));
        c.follow(Some(1));
        assert_eq!(c.until_ps(), Some(HOLD_PS), "a deadline an edge would cut device time to pieces");
        c.advance(1_200_000, 2, &mut e);
        assert_eq!(e, [Edge { ago_ps: 700_000, out: 2, level: true }, Edge { ago_ps: 200_000, out: 2, level: false }]);
        let level = c.level;
        e.clear();
        c.advance(1_000_001 * 500_000, 2, &mut e);
        assert_eq!((e.len(), e.last().unwrap().level, c.level), (MAX_EDGES - 1, !level, !level));
        c.set_hz(0.0);
        assert!(!c.level && c.until_ps().is_none());
    }

    #[test]
    fn a_constant_input_is_an_edge_when_it_is_routed() {
        let (mut f, mut g, mut l) = (Fabric::new(240_000_000, (0, 0)), Gpio::new(), Log { needs: Some(1), ..Default::default() });
        for (n, sel) in [(0, 0x80 | 0x38), (1, 0x80 | 0x3c), (2, 0x80 | 0x40 | 0x3c)] {
            g.write(0x154 + 4 * 39, sel);
            f.dirty = true;
            f.settle(&mut g, &mut [Part { outputs: (0, 0), inputs: &[(39, 1, 0)], device: &mut l }], n);
        }
        assert_eq!(l.seen, [(0, true, 0), (0, false, 1), (0, true, 2)]);
    }
}
