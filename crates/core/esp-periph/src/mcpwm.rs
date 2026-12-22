//! MCPWM, the motor-control PWM: three timers, three operators of two generators each, their dead
//! time, carrier and fault handler, and the capture unit. The registers are the same on every chip
//! that has the block (ESP-IDF `mcpwm_struct.h`; ESP32 TRM, "Motor Control PWM").
//!
//! The unit is simulated event by event in ticks of its source clock: a timer runs round its
//! period to the next count something happens at (zero, period, a compare value), an operator's
//! dead time and carrier name the time of their next edge. Matrix outputs, as `fabric` numbers
//! them: 2 op + generator; inputs: 0..2 SYNC, 3..5 F (fault), 6..8 CAP.
//!
//! From ESP-IDF's tests on the chips: at a count that is both, a compare event goes over the
//! timer's zero (`mcpwm_duty_empty_full`: duty 0 is a constant low); starting a timer that stands at
//! zero is a zero event (`.._action_on_timer_sync_trigger_event`); FH_STATUS shows a fault that is
//! there now, not the brake that stays (`mcpwm_operator_brake_on_gpio_fault`).
//!
//! Guesses: the order of the other simultaneous events (compare B over A over period over zero);
//! that a timer loaded by a sync has no event at that count; the carrier's phase after its first pulse; that a prescaled capture sees rising edges
//! only.
use crate::{fabric::{Edge, PadDevice, When, HOLD_PS, MAX_EDGES}, Device, Gpio, RegRam, WriteEffect, APB_HZ};
use emu_core::ClockDomain;

// events a shadow register can be taken over at, as the UPMETHOD fields have them
const TEZ: u32 = 1;
const TEP: u32 = 2;
const SYNC: u32 = 4;
const FREEZE: u32 = 8;

/// A timer: its place on the ring of counts it goes round at source tick `base`.
#[derive(Clone, Copy, Default, PartialEq, emu_snap::Snap)]
struct Timer { cfg0: u32, running: bool, pos: u32, base: u64 }

/// One path of the dead-time unit: an edge of one kind passes `delay` later than the other.
#[derive(Clone, Copy, Default, PartialEq, emu_snap::Snap)]
struct Delay { out: bool, due: Option<u64> }
/// The carrier on one output: the level it chops and its next edge.
#[derive(Clone, Copy, Default, PartialEq, emu_snap::Snap)]
struct Carrier { input: bool, out: bool, due: Option<u64> }

#[derive(Clone, Copy, Default, PartialEq, emu_snap::Snap)]
struct Operator {
    /// active registers behind the shadows: compare values, actions, continuous force, dead times
    compare: [u32; 2], pending: [bool; 2],
    action: [u32; 2], force: [u32; 2], fed: u32, red: u32,
    /// the generators' levels, the dead-time paths (rising, falling), the carriers, the outputs
    gen: [bool; 2], rising: Delay, falling: Delay, carrier: [Carrier; 2], out: [bool; 2],
    cycle_by_cycle: bool, one_shot: bool,
    /// the timer counted down when the fault came, and the levels it froze for a toggle
    tripped_down: bool, tripped: [bool; 2],
}

impl Operator {
    /// The times of the next edges of the dead-time paths and the carriers.
    fn dues(&mut self) -> [&mut Option<u64>; 4] {
        let [a, b] = &mut self.carrier;
        [&mut self.rising.due, &mut self.falling.due, &mut a.due, &mut b.due]
    }
}
/// `Mcpwm::relative`: timers, operators, interrupt bits, the capture timer's age.
type Relative = ([Timer; 3], [Operator; 3], u32, u64);

#[derive(emu_snap::Snap)]
pub struct Mcpwm {
    regs: RegRam,
    timers: [Timer; 3],
    ops: [Operator; 3],
    /// source ticks so far, and the part of one left over
    t: u64, remainder: u64,
    /// source tick of the next event, `u64::MAX` for none
    due: u64,
    raw: u32,
    /// levels of the inputs (SYNC, F, CAP)
    inputs: [bool; 9],
    /// the capture timer: its value at source tick `cap_base`
    cap_value: u32, cap_base: u64,
    captured: [u32; 3], cap_edges: u32, cap_pulses: [u32; 3],
    follow: u8,
    edges: Vec<Edge>,
    /// timers whose sync output pulses at this moment, for when every timer has moved
    syncs: u8,
    pub clock_enabled: bool,
    /// the group's clock before its prescaler
    pub source_hz: u64,
    /// the capture timer's clock
    pub capture_hz: u64,
    signal_base: u32,
    matrix_bits: u32,
    /// TIMER_STATUS shows the count after the one the timer is at: ESP-IDF's `mcpwm_ll.h` reads it
    /// so on every chip but the ESP32 ("status.value saves the 'next count value'")
    pub status_is_next: bool,
    /// the rate of the ticks `tick` is given (the bus's APB domain)
    pub tick_hz: u64,
}

impl Mcpwm {
    pub fn new(signal_base: u32, matrix_bits: u32) -> Self {
        let mut regs = RegRam::new();
        regs.write(0x10c, 0x55);
        for i in 0..3 {
            regs.write(4 + i * 16, 255 << 8);
            regs.write(0x4c + i * 0x38, 32);
            regs.write(0x58 + i * 0x38, 3 << 15);
        }
        Self { regs, timers: [Timer { cfg0: 255 << 8, ..Default::default() }; 3], ops: Default::default(), t: 0, remainder: 0, due: u64::MAX,
               raw: 0, inputs: [false; 9], cap_value: 0, cap_base: 0, captured: [0; 3], cap_edges: 0, cap_pulses: [0; 3], follow: 0, edges: Vec::new(), syncs: 0,
               clock_enabled: false, source_hz: 160_000_000, capture_hz: APB_HZ, signal_base, matrix_bits, status_is_next: true, tick_hz: APB_HZ }
    }
    fn op_reg(&self, op: usize, off: u32) -> u32 { self.regs.read(0x3c + op as u32 * 0x38 + off) }
    fn timer_for(&self, op: usize) -> usize { ((self.regs.read(0x38) >> (op * 2)) & 3) as usize }
    /// Source ticks of one tick of the group's clock (PWM_clk).
    fn group(&self) -> u64 { (self.regs.read(0) & 255) as u64 + 1 }

    // ------------------------------------------------------------ timers
    fn mode(&self, n: usize) -> u32 { (self.regs.read(8 + n as u32 * 16) >> 3) & 3 }
    fn period(&self, n: usize) -> u32 { (self.timers[n].cfg0 >> 8) & 0xffff }
    /// Source ticks of one count of timer `n`.
    fn step(&self, n: usize) -> u64 { self.group() * ((self.timers[n].cfg0 & 255) as u64 + 1) }
    /// Counts in one round: 0..period up or down, or up to the period and back.
    fn round(&self, n: usize) -> u32 { let p = self.period(n); if self.mode(n) == 3 { (2 * p).max(1) } else { p + 1 } }
    /// The count and direction (down) at place `pos` of the round.
    fn at(&self, n: usize, pos: u32) -> (u32, bool) {
        let p = self.period(n);
        match self.mode(n) { 2 => (p.saturating_sub(pos), true), 3 if pos >= p && p > 0 => (2 * p - pos, true), _ => (pos, false) }
    }
    fn place(&self, n: usize, count: u32, down: bool) -> u32 {
        let p = self.period(n);
        let count = count.min(p);
        match self.mode(n) { 2 => p - count, 3 if down && count > 0 => 2 * p - count, _ => count }
    }
    fn pos_now(&self, n: usize) -> u32 {
        let t = &self.timers[n];
        if !t.running || self.mode(n) == 0 { return t.pos; }
        ((t.pos as u64 + (self.t - t.base) / self.step(n)) % self.round(n) as u64) as u32
    }
    /// Start counting from the timer's place now under new registers `change` writes.
    fn retime(&mut self, n: usize, change: impl FnOnce(&mut Self)) {
        let (count, down) = self.at(n, self.pos_now(n));
        // the part of a count already gone stays gone
        let into = if self.timers[n].running && self.mode(n) != 0 { (self.t - self.timers[n].base) % self.step(n) } else { 0 };
        change(self);
        self.timers[n].pos = self.place(n, count, down);
        self.timers[n].base = self.t - into.min(self.step(n) - 1);
    }
    fn set_timer_cfg0(&mut self, n: usize) {
        let v = self.regs.read(4 + n as u32 * 16);
        if v != self.timers[n].cfg0 { self.retime(n, |m| m.timers[n].cfg0 = v); }
    }
    /// The place of timer `n`'s next event and the source tick it comes at.
    fn next_event(&self, n: usize) -> Option<(u64, u32)> {
        let t = &self.timers[n];
        if !t.running || self.mode(n) == 0 || !self.clock_enabled { return None; }
        let (round, period, updown) = (self.round(n), self.period(n), self.mode(n) == 3);
        let mut best = u32::MAX;
        let mut consider = |pos: u32| { let d = (pos + round - t.pos % round) % round; best = best.min(if d == 0 { round } else { d }); };
        consider(self.place(n, 0, false));
        consider(self.place(n, period, updown));
        for op in 0..3 {
            if self.timer_for(op) != n { continue; }
            for c in self.ops[op].compare { if c <= period { consider(self.place(n, c, false)); if updown { consider(self.place(n, c, true)); } } }
        }
        Some((t.base + best as u64 * self.step(n), (t.pos + best) % round))
    }
    /// Timer `n` reached place `pos`: its events.
    fn reach(&mut self, n: usize, pos: u32, started: bool) {
        self.timers[n].pos = pos;
        self.timers[n].base = self.t;
        let (count, down) = self.at(n, pos);
        let (zero, full) = (count == 0, count == self.period(n));
        let moment = if zero { TEZ } else { 0 } | if full { TEP } else { 0 };
        if zero { self.raw |= 1 << (3 + n); }
        if full { self.raw |= 1 << (6 + n); }
        if zero && (self.timers_upmethod(n) & 1) != 0 { self.set_timer_cfg0(n); }
        for op in 0..3 {
            if self.timer_for(op) != n { continue; }
            if zero || full { self.take_shadows(op, moment, false); self.refresh_cycle_by_cycle(op, moment); }
            let hit = self.ops[op].compare.map(|c| c == count);
            for (cmp, &hit) in hit.iter().enumerate() { if hit { self.raw |= 1 << (15 + op + cmp * 3); } }
            // UTEZ, UTEP, UTEA, UTEB at bits 0, 2, 4, 6 of the actions; counting down 12 higher
            let shift = if down { 12 } else { 0 };
            for g in 0..2 {
                let action = self.ops[op].action[g] >> shift;
                let mut act = 0;
                for (happened, at) in [(zero, 0), (full, 2), (hit[0], 4), (hit[1], 6)] { if happened && action >> at & 3 != 0 { act = action >> at & 3; } }
                self.act(op, g, act);
            }
            let force = moment | if hit[0] { 4 } else { 0 } | if hit[1] { 8 } else { 0 };
            self.take_force(op, force);
            self.drive(op);
        }
        let stop = match self.regs.read(8 + n as u32 * 16) & 7 { 0 | 3 => zero, 1 | 4 => full, _ => false };
        if stop && !started { self.timers[n].running = false; self.raw |= 1 << n; }
        let out = (self.regs.read(0xc + n as u32 * 16) >> 2) & 3;
        if (out == 1 && zero) || (out == 2 && full) { self.syncs |= 1 << n; }
    }
    fn timers_upmethod(&self, n: usize) -> u32 { (self.regs.read(4 + n as u32 * 16) >> 24) & 3 }

    // ------------------------------------------------------------ synchronisation
    /// Timer `n`'s sync output pulses: the timers and the capture timer listening to it.
    fn sync_out(&mut self, n: usize, depth: u32) {
        for m in 0..3 { if self.regs.read(0x34) >> (3 * m) & 7 == n as u32 + 1 { self.sync_in(m, depth + 1); } }
        self.capture_sync(n as u32 + 1);
    }
    /// The timers' sync outputs of this moment: a timer that reaches zero at the moment it is loaded
    /// has its zero event first.
    fn send_syncs(&mut self) { for n in 0..3 { if self.syncs & 1 << n != 0 { self.syncs &= !(1 << n); self.sync_out(n, 0); } } }
    fn sync_in(&mut self, n: usize, depth: u32) {
        if depth > 3 { return; }                                            // timers chained in a circle
        let sync = self.regs.read(0xc + n as u32 * 16);
        if sync & 1 != 0 {
            if self.timers_upmethod(n) & 2 != 0 { self.set_timer_cfg0(n); }
            let pos = self.place(n, (sync >> 4) & 0xffff, sync & (1 << 20) != 0);
            self.timers[n].pos = pos;
            self.timers[n].base = self.t;
        }
        for op in 0..3 { if self.timer_for(op) == n { self.take_shadows(op, SYNC, false); self.take_force(op, 16); self.trigger(op, 3); self.drive(op); } }
        if (sync >> 2) & 3 == 0 { self.sync_out(n, depth); }
    }
    fn capture_sync(&mut self, source: u32) {
        let cfg = self.regs.read(0xe8);
        if cfg & 2 != 0 && (cfg >> 2) & 7 == source { self.load_capture(); }
    }
    fn load_capture(&mut self) { self.cap_value = self.regs.read(0xec); self.cap_base = self.t; }

    // ------------------------------------------------------------ operators
    /// Take the shadow registers of operator `op` over at event `moment` (`force`: at once).
    fn take_shadows(&mut self, op: usize, moment: u32, force: bool) {
        let global = self.regs.read(0x10c);
        if !force && (global & 1 == 0 || global & (1 << (2 + op * 2)) == 0) { return; }
        let due = |method: u32| force || method == 0 || (method & FREEZE == 0 && method & moment != 0);
        let methods = self.op_reg(op, 0);
        for cmp in 0..2 {
            if due(methods >> (cmp * 4) & 15) { self.ops[op].compare[cmp] = self.op_reg(op, 4 + 4 * cmp as u32) & 0xffff; self.ops[op].pending[cmp] = false; }
        }
        if due(self.op_reg(op, 0xc) & 15) { self.ops[op].action = [self.op_reg(op, 0x14), self.op_reg(op, 0x18)]; }
        let dt = self.op_reg(op, 0x1c);
        if due(dt & 15) { self.ops[op].fed = self.op_reg(op, 0x20) & 0xffff; }
        if due(dt >> 4 & 15) { self.ops[op].red = self.op_reg(op, 0x24) & 0xffff; }
    }
    /// The continuous force modes: UPMETHOD 0 at once, else at TEZ, TEP, TEA, TEB, sync, or never.
    fn take_force(&mut self, op: usize, moment: u32) {
        let force = self.op_reg(op, 0x10);
        let method = force & 0x3f;
        if method == 0 || (method & 32 == 0 && method & moment != 0) { self.ops[op].force = [force >> 6 & 3, force >> 8 & 3]; }
    }
    fn act(&mut self, op: usize, g: usize, action: u32) {
        let level = &mut self.ops[op].gen[g];
        match action { 1 => *level = false, 2 => *level = true, 3 => *level = !*level, _ => {} }
    }
    /// A trigger event (0..2 a fault, 3 a sync) for the generators that have it as T0 or T1.
    fn trigger(&mut self, op: usize, event: u32) {
        let select = self.op_reg(op, 0xc);
        let n = self.timer_for(op);
        let down = n < 3 && self.at(n, self.pos_now(n)).1;
        for (which, at) in [(select >> 4 & 7, 8), (select >> 7 & 7, 10)] {
            if which == event { for g in 0..2 { let a = self.ops[op].action[g] >> (at + if down { 12 } else { 0 }) & 3; self.act(op, g, a); } }
        }
    }
    /// Bring the operator's outputs in line with its generators: dead time, carrier, faults.
    fn drive(&mut self, op: usize) {
        let o = self.ops[op];
        let generated: [bool; 2] = [0, 1].map(|g| match o.force[g] { 1 => false, 2 => true, _ => o.gen[g] });
        let dt = self.op_reg(op, 0x1c);
        let (on, tick) = (|bit: u32| dt & 1 << bit != 0, if dt & 1 << 17 != 0 { self.step(self.timer_for(op).min(2)) } else { self.group() });
        let t = self.t;
        let o = &mut self.ops[op];
        // an edge of `kind` passes after the delay; the other at once, and calls off one on its way
        let pass = |d: &mut Delay, input: bool, kind: bool, delay: u64| {
            if input == kind { if d.out != kind { if d.due.is_none() { d.due = Some(t + delay); } if d.due.is_some_and(|due| due <= t) { d.out = kind; d.due = None; } } }
            else { d.out = input; d.due = None; }
        };
        pass(&mut o.rising, generated[usize::from(on(11))], true, (o.red as u64 + 1) * tick);
        let red = o.rising.out ^ on(13);
        pass(&mut o.falling, if on(8) { red } else { generated[usize::from(on(12))] }, false, (o.fed as u64 + 1) * tick);
        let fed = o.falling.out ^ on(14);
        // the bypass switches (S1, S0) feed the paths the swap switches (S6, S7) choose from
        let paths = [if on(15) { generated[0] } else { red }, if on(16) { generated[1] } else { fed }];
        let dead = [paths[usize::from(on(9))], paths[1 - usize::from(on(10))]];
        let mut out = dead;
        let carrier = self.op_reg(op, 0x28);
        if carrier & 1 != 0 {
            let cycle = 8 * ((carrier >> 1 & 15) as u64 + 1) * self.group();
            let high = cycle * (carrier >> 5 & 7) as u64 / 8;
            for g in 0..2 {
                let c = &mut self.ops[op].carrier[g];
                let input = dead[g] ^ (carrier & 1 << 13 != 0);
                if input != c.input {
                    *c = Carrier { input, out: input, due: input.then(|| t + ((carrier >> 8 & 15) as u64 + 1) * cycle) };
                } else if let Some(due) = c.due.filter(|&due| due <= t) {
                    c.out = !c.out;
                    c.due = Some(due + if c.out { high } else { cycle - high }.max(1));
                }
                out[g] = c.out ^ (carrier & 1 << 12 != 0);
            }
        } else { self.ops[op].carrier = Default::default(); }
        let o = self.ops[op];
        let faults = self.op_reg(op, 0x2c);
        for g in 0..2 {
            // A_CBC_D, A_CBC_U, A_OST_D, A_OST_U from bit 8, B's from bit 16
            let mode = |one_shot: bool| faults >> (8 + 8 * g + if one_shot { 4 } else { 0 } + if o.tripped_down { 0 } else { 2 }) & 3;
            let mode = if o.one_shot { mode(true) } else if o.cycle_by_cycle { mode(false) } else { 0 };
            match mode { 1 => out[g] = false, 2 => out[g] = true, 3 => out[g] = !o.tripped[g], _ => {} }
            if out[g] != o.out[g] {
                self.ops[op].out[g] = out[g];
                let k = op * 2 + g;
                // (`ago_ps` holds the source tick until `finish_edges`)
                if self.follow & 1 << k != 0 && self.edges.len() < MAX_EDGES { self.edges.push(Edge { ago_ps: self.t, out: k as u32, level: out[g] }); }
            }
        }
    }
    fn finish_edges(&mut self, from: usize) {
        let (t, hz) = (self.t, self.source_hz.max(1));
        for e in &mut self.edges[from..] { e.ago_ps = ((t - e.ago_ps) as u128 * 1_000_000_000_000 / hz as u128) as u64; }
    }

    // ------------------------------------------------------------ faults
    /// Fault input `f` is at its active level and detected.
    fn fault_active(&self, f: usize) -> bool { let v = self.regs.read(0xe4); v & 1 << f != 0 && self.inputs[3 + f] == (v & 8 << f != 0) }
    fn trip(&mut self, op: usize, one_shot: bool) {
        let n = self.timer_for(op).min(2);
        let down = self.at(n, self.pos_now(n)).1;
        let o = &mut self.ops[op];
        if !o.one_shot && !o.cycle_by_cycle { o.tripped_down = down; o.tripped = o.out; }
        if one_shot { o.one_shot = true; self.raw |= 1 << (24 + op); } else { o.cycle_by_cycle = true; self.raw |= 1 << (21 + op); }
        self.drive(op);
    }
    fn fault_change(&mut self, f: usize, was: bool) {
        let active = self.fault_active(f);
        if active == was { return; }
        self.raw |= 1 << (f + if active { 9 } else { 12 });
        if !active { return; }
        for op in 0..3 {
            self.trigger(op, f as u32);
            let enabled = self.op_reg(op, 0x2c);
            if enabled & 1 << (7 - f) != 0 { self.trip(op, true); }
            if enabled & 1 << (3 - f) != 0 { self.trip(op, false); }
            self.drive(op);
        }
    }
    /// CBCPULSE: a cycle-by-cycle stop ends at the timer's zero or period once the fault is gone.
    fn refresh_cycle_by_cycle(&mut self, op: usize, moment: u32) {
        if !self.ops[op].cycle_by_cycle || self.op_reg(op, 0x30) >> 1 & 3 & moment == 0 { return; }
        let enabled = self.op_reg(op, 0x2c);
        if !(0..3).any(|f| enabled & 1 << (3 - f) != 0 && self.fault_active(f)) { self.ops[op].cycle_by_cycle = false; }
    }

    // ------------------------------------------------------------ capture
    /// The capture timer `ago_ps` before now.
    fn capture_count(&self, ago_ps: u64) -> u32 {
        if self.regs.read(0xe8) & 1 == 0 { return self.cap_value; }
        let ticks = (self.t - self.cap_base) as u128 * self.capture_hz as u128 / self.source_hz.max(1) as u128;
        self.cap_value.wrapping_add(ticks as u32).wrapping_sub((ago_ps as u128 * self.capture_hz as u128 / 1_000_000_000_000) as u32)
    }
    fn capture(&mut self, ch: usize, falling: bool, ago_ps: u64) {
        self.captured[ch] = self.capture_count(ago_ps);
        self.cap_edges = self.cap_edges & !(1 << ch) | u32::from(falling) << ch;
        self.raw |= 1 << (27 + ch);
    }

    // ------------------------------------------------------------ time
    fn refresh_due(&mut self) {
        let ops = self.ops.iter().flat_map(|o| [o.rising.due, o.falling.due, o.carrier[0].due, o.carrier[1].due]).flatten();
        self.due = (0..3).filter_map(|n| self.next_event(n).map(|e| e.0)).chain(ops).min().unwrap_or(u64::MAX);
    }
    /// Everything that decides what comes next, times relative to now.
    fn relative(&self) -> Relative {
        let since = |at: u64| self.t.wrapping_sub(at);
        let mut ops = self.ops;
        for o in &mut ops { for d in o.dues() { *d = d.map(since); } }
        let timers = [0, 1, 2].map(|n| { let t = self.timers[n]; Timer { base: if t.running { since(t.base) } else { 0 }, ..t } });
        (timers, ops, self.raw, if self.regs.read(0xe8) & 2 != 0 { since(self.cap_base) } else { 0 })
    }
    fn advance(&mut self, to: u64) {
        // the unit left to itself repeats: once it stands as it stood before, whole rounds of it are
        // passed over (Brent: compare with the state at the 64th, 128th, .. event), so that a long
        // step of time costs what its rounds do, not its length
        let (mut events, mut mark, mut kept) = (0u64, 64u64, None::<(u64, Relative)>);
        while self.due <= to {
            self.t = self.due;
            for n in 0..3 { if let Some((at, pos)) = self.next_event(n) { if at <= self.t { self.reach(n, pos, false); } } }
            self.send_syncs();
            for op in 0..3 {
                let o = &self.ops[op];
                if [o.rising.due, o.falling.due, o.carrier[0].due, o.carrier[1].due].iter().flatten().any(|&d| d <= self.t) { self.drive(op); }
            }
            self.refresh_due();
            events += 1;
            if events < 64 || (self.follow != 0 && self.edges.len() < MAX_EDGES) { continue; }
            let now = self.relative();
            match &kept {
                Some((at, state)) if *state == now => {
                    let rounds = (to - self.t) / (self.t - at).max(1) * (self.t - at);
                    self.t += rounds;
                    for t in &mut self.timers { t.base += rounds; }
                    for o in &mut self.ops { for d in o.dues() { *d = d.map(|d| d + rounds); } }
                    if self.regs.read(0xe8) & 2 != 0 { self.cap_base += rounds; }
                    self.refresh_due();
                    (mark, kept) = (u64::MAX, None);
                }
                _ if events >= mark => { mark = events * 2; kept = Some((self.t, now)); }
                _ => {}
            }
        }
        self.t = to;
    }
    /// Whether time changes anything here.
    fn busy(&self) -> bool { self.clock_enabled && (self.due != u64::MAX || self.regs.read(0xe8) & 1 != 0 || self.timers.iter().any(|t| t.running)) }

    fn settings(&self, timer: usize) -> Option<(u64, u64)> {
        if !self.clock_enabled || timer >= 3 { return None; }
        let control = self.regs.read(8 + timer as u32 * 16);
        if control & 7 < 2 || control & 7 > 4 || (control >> 3) & 3 != 1 { return None; }
        Some((self.step(timer), self.period(timer) as u64 + 1))
    }
    /// The PWM signal on `pin` as a board sees it (frequency, duty of 65535): a servo or motor
    /// drive's plain pulse; `None` for waveforms these two numbers do not describe.
    pub fn output(&self, gpio: &Gpio, pin: u8) -> Option<(f64, u32)> {
        let route = *gpio.func_out_sel.get(pin as usize)?;
        if gpio.enable & (1u64 << pin) == 0 { return None; }
        let channel = (route & ((1 << self.matrix_bits) - 1)).checked_sub(self.signal_base)? as usize;
        if channel >= 6 { return None; }
        let operator = channel / 2;
        let generator = channel % 2;
        let (divider, period) = self.settings(self.timer_for(operator))?;
        let base = 0x3c + operator as u32 * 0x38;
        // Carrier modulation, dead time and alternate source routing do not describe a servo pulse.
        if self.regs.read(base + 0x28) & 1 != 0 || self.regs.read(base + 0x1c) & 0x7f00 != 0 { return None; }
        if self.regs.read(base + 0x1c) & (1 << (15 + generator)) == 0 { return None; }
        let force = (self.regs.read(base + 0x10) >> (6 + generator * 2)) & 3;
        let action = self.regs.read(base + 0x14 + generator as u32 * 4);
        if action & ((3 << 2) | (15 << 8)) != 0 { return None; }
        let mut high = match force {
            1 => 0,
            2 => period,
            _ => {
                let empty = action & 3;
                let mut selected = None;
                for cmp in 0..2 {
                    let compare_action = (action >> (4 + cmp * 2)) & 3;
                    if compare_action == 0 { continue; }
                    if selected.is_some() { return None; }
                    let tick = self.ops[operator].compare[cmp] as u64;
                    if tick > period { return None; }
                    selected = Some(match (empty, compare_action) {
                        (2, 1) => tick,
                        (1, 2) => period - tick,
                        _ => return None,
                    });
                }
                selected?
            }
        };
        if route & (1 << self.matrix_bits) != 0 { high = period - high; }
        Some((self.source_hz as f64 / divider as f64 / period as f64, ((high * 65535 + period / 2) / period) as u32))
    }
}

impl PadDevice for Mcpwm {
    fn level(&self, out: u32) -> bool { self.ops[out as usize / 2].out[out as usize % 2] }
    fn follow(&mut self, out: u32, every: Option<u32>) { self.follow = self.follow & !(1 << out) | u8::from(every.is_some()) << out; }
    fn edges(&mut self) -> Option<&mut Vec<Edge>> { Some(&mut self.edges) }
    fn input(&mut self, n: u32, level: bool, when: When) {
        let n = n as usize;
        if self.inputs[n] == level { return; }
        let from = self.edges.len();
        match n {
            0..=2 => {
                self.inputs[n] = level;
                if level != (self.regs.read(0x34) & 1 << (9 + n) != 0) {
                    for m in 0..3 { if self.regs.read(0x34) >> (3 * m) & 7 == n as u32 + 4 { self.sync_in(m, 0); } }
                    self.capture_sync(n as u32 + 4);
                }
            }
            3..=5 => { let was = self.fault_active(n - 3); self.inputs[n] = level; self.fault_change(n - 3, was); }
            _ => {
                self.inputs[n] = level;
                let ch = n - 6;
                let cfg = self.regs.read(0xf0 + 4 * ch as u32);
                if cfg & 1 == 0 { return; }
                let rising = level != (cfg & 1 << 11 != 0);
                let prescale = cfg >> 3 & 0xff;
                if rising {
                    self.cap_pulses[ch] += 1;
                    if self.cap_pulses[ch] > prescale { self.cap_pulses[ch] = 0; if cfg & 4 != 0 { self.capture(ch, false, when.ago_ps); } }
                } else if prescale == 0 && cfg & 2 != 0 { self.capture(ch, true, when.ago_ps); }
            }
        }
        self.refresh_due();
        self.finish_edges(from);
    }
    fn needs(&self, n: u32) -> Option<u32> {
        let used = match n {
            0..=2 => (0..3).any(|m| self.regs.read(0x34) >> (3 * m) & 7 == n + 4) || (self.regs.read(0xe8) & 2 != 0 && self.regs.read(0xe8) >> 2 & 7 == n + 4),
            3..=5 => self.regs.read(0xe4) & 1 << (n - 3) != 0,
            _ => self.regs.read(0xf0 + 4 * (n - 6)) & 1 != 0,
        };
        // an input nothing uses still follows its level, so that enabling it is no edge
        Some(if used { 1 } else { 1 << 20 })
    }
}

impl Device for Mcpwm {
    fn read(&mut self, off: u32) -> u32 {
        for n in 0..3usize {
            if off == 0x10 + n as u32 * 16 {
                let pos = self.pos_now(n);
                let (count, down) = self.at(n, pos);
                let shown = if self.status_is_next && self.mode(n) != 0 { self.at(n, (pos + 1) % self.round(n)).0 } else { count };
                return shown | u32::from(down) << 16;
            }
            let base = 0x3c + n as u32 * 0x38;
            let o = &self.ops[n];
            if off == base { return self.regs.read(off) & !0x300 | u32::from(o.pending[0]) << 8 | u32::from(o.pending[1]) << 9; }
            if off == base + 0x34 {
                let enabled = self.regs.read(base + 0x2c);
                return (0..3).filter(|&f| self.fault_active(f)).fold(0, |v, f| v | enabled >> (3 - f) & 1 | (enabled >> (7 - f) & 1) << 1);
            }
        }
        match off {
            0xe4 => self.regs.read(off) & 0x3f | (0..3).fold(0, |m, f| m | u32::from(self.fault_active(f)) << (6 + f)),
            0xfc | 0x100 | 0x104 => self.captured[((off - 0xfc) / 4) as usize],
            0x108 => self.cap_edges,
            0x114 => self.raw,
            0x118 => self.raw & self.regs.read(0x110),
            0x11c => 0,
            _ => self.regs.fallback_read(off),
        }
    }
    fn write(&mut self, off: u32, value: u32) -> WriteEffect {
        let from = self.edges.len();
        let old = self.regs.read(off);
        match off {
            0x114 | 0x118 => return WriteEffect::NONE,
            0x11c => { self.raw &= !value; return WriteEffect::NONE; }
            0x00 => { for n in 0..3 { self.retime(n, |_| {}); } self.regs.write(off, value); for n in 0..3 { self.timers[n].base = self.t; } }
            0x10c => {
                self.regs.write(off, value);
                let changed = old ^ value;
                if changed & 2 != 0 { for n in 0..3 { self.set_timer_cfg0(n); } }
                for op in 0..3 { if changed & (2 | 1 << (3 + op * 2)) != 0 { self.take_shadows(op, 0, true); self.drive(op); } }
            }
            0xe4 => {
                let was = [0, 1, 2].map(|f| self.fault_active(f));
                self.regs.write(off, value & 0x3f);
                for (f, &was) in was.iter().enumerate() { self.fault_change(f, was); }
            }
            0xe8 => {
                if (old ^ value) & 1 != 0 { self.cap_value = self.capture_count(0); self.cap_base = self.t; }
                self.regs.write(off, value & !(1 << 5));
                if value & (1 << 5) != 0 { self.load_capture(); }                 // CAP_SYNC_SW
            }
            0xf0 | 0xf4 | 0xf8 => {
                self.regs.write(off, value & !(1 << 12));
                let ch = ((off - 0xf0) / 4) as usize;
                if value & 1 == 0 { self.cap_pulses[ch] = 0; }
                if value & (1 << 12) != 0 && value & 1 != 0 { self.capture(ch, false, 0); }   // CAPn_SW
            }
            _ if (4..0x34).contains(&off) && off & 0xf != 0 => {
                let n = ((off - 4) / 16) as usize;
                match off & 0xf {
                    4 => { self.regs.write(off, value); if value & (3 << 24) == 0 { self.set_timer_cfg0(n); } }
                    8 => {
                        self.retime(n, |m| m.regs.write(off, value));
                        if value & 7 >= 2 && !self.timers[n].running {
                            self.timers[n].running = true;
                            if self.clock_enabled && self.mode(n) != 0 { let pos = self.timers[n].pos; self.reach(n, pos, true); self.send_syncs(); }
                        }
                    }
                    _ => { self.regs.write(off, value); if (old ^ value) & 2 != 0 { self.sync_in(n, 0); } }      // TIMER_SYNC_SW toggled
                }
            }
            _ if (0x3c..0xe4).contains(&off) => {
                let op = ((off - 0x3c) / 0x38) as usize;
                self.regs.write(off, value);
                match (off - 0x3c) % 0x38 {
                    r @ (4 | 8) => { self.ops[op].pending[(r / 4 - 1) as usize] = true; self.take_shadows(op, 0, false); }
                    0x10 => {
                        // a toggle of NCIFORCE forces the level once, until the next event
                        for g in 0..2 { if (old ^ value) & 1 << (10 + 3 * g) != 0 { self.act(op, g, value >> (11 + 3 * g) & 3); } }
                        self.take_force(op, 0);
                    }
                    0x30 => {
                        if value & !old & 1 != 0 { self.ops[op].one_shot = false; }                  // CLR_OST, a rising edge
                        let enabled = self.op_reg(op, 0x2c);
                        if (old ^ value) & 8 != 0 && enabled & 1 != 0 { self.trip(op, false); }      // FORCE_CBC toggled
                        if (old ^ value) & 16 != 0 && enabled & 16 != 0 { self.trip(op, true); }     // FORCE_OST toggled
                    }
                    _ => self.take_shadows(op, 0, false),
                }
                self.drive(op);
            }
            _ => self.regs.fallback_write(off, value),
        }
        self.refresh_due();
        self.finish_edges(from);
        WriteEffect::NONE
    }
    fn clock(&self) -> Option<ClockDomain> { self.busy().then_some(ClockDomain::Apb) }
    fn irq_sources(&self) -> u64 { u64::from(self.raw & self.regs.read(0x110) != 0) }
    fn tick(&mut self, ticks: u64) {
        if !self.clock_enabled { return; }
        let scaled = self.remainder as u128 + ticks as u128 * self.source_hz as u128;
        self.remainder = (scaled % self.tick_hz as u128) as u64;
        let to = self.t.wrapping_add((scaled / self.tick_hz as u128) as u64);
        let from = self.edges.len();
        self.advance(to);
        self.finish_edges(from);
    }
    fn has_deadline(&self) -> bool { true }
    /// The next event, while something outside could notice it: an enabled interrupt of the timers
    /// and operators, or a followed output.
    fn next_deadline(&self) -> Option<u64> {
        if self.due == u64::MAX || !self.clock_enabled || (self.follow == 0 && self.regs.read(0x110) & 0x07ff_ffff == 0) { return None; }
        let due = (((self.due - self.t) as u128 * self.tick_hz as u128).saturating_sub(self.remainder as u128)).div_ceil(self.source_hz.max(1) as u128) as u64;
        Some(if self.regs.read(0x110) & 0x07ff_ffff == 0 { due.max(self.tick_hz / 1_000_000 * HOLD_PS / 1_000_000) } else { due })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// A step of a second costs a few rounds, and ends where many short steps do.
    #[test]
    fn a_long_step_ends_where_short_ones_do() {
        let unit = || {
            let mut m = Mcpwm::new(0, 8);
            m.clock_enabled = true;
            for (n, period, mode) in [(0, 9, 1), (1, 6, 3)] {
                m.write(4 + n * 16, period << 8 | 1);
                m.write(8 + n * 16, mode << 3 | 2);
            }
            m.write(0x38, 1 << 2);
            m.write(0x40, 3);
            // toggle at the compare value, dead time on both edges
            for op in 0..2 { let o = 0x3c + op * 0x38; m.write(o + 0x14, 3 << 4 | 3 << 16); m.write(o + 0x20, 3); m.write(o + 0x24, 2); m.write(o + 0x1c, 1 << 12); }
            m
        };
        let (mut long, mut short) = (unit(), unit());
        let ticks = 3_000_017;
        long.tick(ticks);
        for _ in 0..ticks / 100 { short.tick(100); }
        short.tick(ticks % 100);
        assert_eq!((long.t, long.raw, long.due), (short.t, short.raw, short.due));
        assert!(long.relative() == short.relative());
        let start = std::time::Instant::now();
        long.tick(80_000_000);
        assert!(start.elapsed().as_millis() < 100);
    }
    #[test]
    fn mcpwm_latches_compare_at_timer_boundary_and_routes_generator() {
        let mut pwm = Mcpwm::new(160, 9);
        pwm.clock_enabled = true;
        pwm.write(0, 15);
        pwm.write(4, (19999 << 8) | 9);
        pwm.write(0x3c, 1);
        pwm.write(0x40, 1500);
        pwm.write(0x50, 2 | (1 << 4));
        pwm.write(8, 2 | (1 << 3));
        let mut gpio = Gpio::new();
        gpio.enable = 1 << 4;
        gpio.func_out_sel[4] = 160;
        // starting at zero is a zero event, which takes the compare value over
        assert_eq!(pwm.output(&gpio, 4), Some((50.0, 4915)));
        assert_eq!(pwm.read(0x3c) & 256, 0);
        pwm.tick(1_600_000);
        pwm.write(0x40, 2000);
        assert_ne!(pwm.read(0x3c) & 256, 0);
        pwm.tick(100_000);
        assert_eq!(pwm.output(&gpio, 4), Some((50.0, 4915)));
        assert_eq!(pwm.read(0x10), 1251, "the next count");
        pwm.tick(1_500_000);
        assert_eq!(pwm.output(&gpio, 4), Some((50.0, 6554)));
        pwm.write(0x110, 1 << 3);
        assert_ne!(pwm.irq_sources(), 0);
        pwm.write(0x11c, 1 << 3);
        assert_eq!(pwm.irq_sources(), 0);
        gpio.func_out_sel[4] = 166;
        assert!(pwm.output(&gpio, 4).is_none());
        gpio.func_out_sel[4] = 160 | (1 << 9);
        assert_eq!(pwm.output(&gpio, 4), Some((50.0, 58982)));
        gpio.enable = 0;
        assert!(pwm.output(&gpio, 4).is_none());
        gpio.enable = 1 << 4;
        pwm.clock_enabled = false;
        assert!(pwm.output(&gpio, 4).is_none());
    }
    #[test]
    fn generators_keep_independent_compare_values_and_reject_unsupported_waveforms() {
        let mut pwm = Mcpwm::new(166, 9);
        pwm.clock_enabled = true;
        pwm.write(0, 15);
        pwm.write(4, (19999 << 8) | 9);
        pwm.write(8, 2 | (1 << 3));
        pwm.write(0x40, 1000);
        pwm.write(0x44, 2000);
        pwm.write(0x50, 2 | (1 << 4));
        pwm.write(0x54, 2 | (1 << 6));
        let mut gpio = Gpio::new();
        gpio.enable = (1 << 4) | (1 << 5);
        gpio.func_out_sel[4] = 166;
        gpio.func_out_sel[5] = 167;
        assert_eq!(pwm.output(&gpio, 4), Some((50.0, 3277)));
        assert_eq!(pwm.output(&gpio, 5), Some((50.0, 6554)));
        pwm.write(0x64, 1);
        assert!(pwm.output(&gpio, 4).is_none());
        pwm.write(0x64, 0);
        pwm.write(8, 2 | (2 << 3));
        assert!(pwm.output(&gpio, 4).is_none());
    }
    #[test]
    fn dead_time_and_extra_generator_actions_have_no_snapshot() {
        let mut pwm = Mcpwm::new(87, 8);
        pwm.clock_enabled = true;
        pwm.write(4, 99 << 8);
        pwm.write(8, 2 | (1 << 3));
        pwm.write(0x40, 25);
        pwm.write(0x44, 75);
        pwm.write(0x50, 2 | (1 << 4));
        pwm.write(0x54, 2 | (1 << 6));
        let mut gpio = Gpio::new();
        gpio.enable = 1;
        for generator in 0..2 {
            gpio.func_out_sel[0] = 87 + generator;
            let expected = pwm.output(&gpio, 0);
            assert!(expected.is_some());
            pwm.write(0x58, (3 << 15) & !(1 << (15 + generator)));
            assert!(pwm.output(&gpio, 0).is_none());
            pwm.write(0x58, 3 << 15);
            let off = 0x50 + generator * 4;
            let action = pwm.read(off);
            for shift in [2, 8, 10] {
                for value in 1..=3 {
                    pwm.write(off, action | (value << shift));
                    assert!(pwm.output(&gpio, 0).is_none());
                }
            }
            pwm.write(off, action);
            assert_eq!(pwm.output(&gpio, 0), expected);
        }
    }
    #[test]
    fn source_clock_scales_frequency_and_counter() {
        let mut pwm = Mcpwm::new(87, 8);
        pwm.clock_enabled = true;
        pwm.source_hz = 40_000_000;
        pwm.write(4, 99 << 8);
        pwm.write(8, 2 | (1 << 3));
        pwm.write(0x40, 50);
        pwm.write(0x50, 2 | (1 << 4));
        let mut gpio = Gpio::new();
        gpio.enable = 1;
        gpio.func_out_sel[0] = 87;
        assert_eq!(pwm.output(&gpio, 0), Some((400_000.0, 32768)));
        pwm.status_is_next = false;
        pwm.tick(1);
        assert_eq!(pwm.read(0x10), 0);
        pwm.tick(1);
        assert_eq!(pwm.read(0x10), 1);
    }
}
