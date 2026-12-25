//! PCNT, the pulse counters: eight units on the ESP32, four on the later chips, with the same
//! registers (ESP-IDF `pcnt_reg.h`, `pcnt_struct.h` of each chip). A unit has two channels, each
//! with an edge input and a level input from the GPIO matrix; edges move the unit's counter up or
//! down as its CONF0 says, and the counter's watch points raise the unit's interrupt.
//!
//! Inputs, as `fabric` numbers them: 4 u + 0 and + 1 the channels' edge inputs, + 2 and + 3 their
//! level inputs (the order of `PCNT_SIG_CH0_IN0_IDX` ..); 32 + u the clear input of the C5, P4 and S31
//! (`PCNT_RST_IN0_IDX`), which zeroes the counter when it goes high.
//!
//! STATUS: at every watch-point event the unit's latches are written anew, so that they name the
//! points this event reached. Bits 1:0 say how the counter last came to zero or passed it: 0 from
//! above, 1 from below, 2 from negative to positive, 3 from positive to negative
//! (`pcnt_unit_zero_cross_mode_t`, hal/pcnt_types.h, which ESP-IDF's test pcnt_zero_cross_mode
//! confirms on the chips; `pcnt_struct.h` calls 2 and 3 "negative" and "positive").
//!
//! The glitch filter drops pulses shorter than FILTER_THRES APB cycles.
//!
//! A limit clears the counter whether or not its event is on: ESP-IDF's test
//! pcnt_step_notify_event_bidirectional counts to 100 with only the low limit's event on and reads 0
//! (test_pulse_cnt.c#L911-L945 of esp-idf bd705822). With both fields 0 and the events off there is no
//! limit, and the counter goes round from 32767 to -32768 and back (esp-hal 4ea7589f,
//! hil-test/src/bin/misc_drivers.rs#L692-L734, `test_unit_count_range`).
//!
//! Known discrepancies: a limit that has not its sign is none here, also with its event on. For a low
//! one esp-hal reports the event of the high limit at -32768 (src/pcnt/unit.rs#L139-L141, "tested on
//! an esp32s3").
use crate::{fabric::{PadDevice, When}, Device, RegRam, WriteEffect};

const H_LIM: u32 = 1 << 12;
const L_LIM: u32 = 1 << 13;
const THRES0: u32 = 1 << 14;
const THRES1: u32 = 1 << 15;
const ZERO: u32 = 1 << 11;

/// The number of the first clear input.
const CLEAR: u32 = 32;

/// A unit's input behind the glitch filter: the level it takes, and the change not yet as old as
/// the filter's threshold.
#[derive(Clone, Copy, Default, emu_snap::Snap)]
struct Input { level: bool, raw: bool, since: u64 }

#[derive(emu_snap::Snap)]
pub struct Pcnt {
    units: u8,
    pub conf: [[u32; 3]; 8], pub cnt: [i16; 8], latched: [u32; 8],
    pub int_raw: u32, pub int_ena: u32, pub ctrl: u32,
    inputs: [[Input; 4]; 8],
    /// what the edges of one moment add up to: both channels of a unit count as one step
    step: [i32; 8], step_at: u64,
    ram: RegRam,
    /// words a unit has in the block: 3 (CONF0..2), 4 with CONF3 (the C5 and S31: step events, which
    /// are not modelled)
    words: u32, conf3: [u32; 8],
    pub events: u64,
    /// bus cycles in an APB cycle, for the filter
    per_apb: u64,
    now: u64,
}

impl Pcnt {
    /// `units` counters; `per_apb`: bus cycles per APB cycle.
    pub fn new(units: u8, per_apb: u64) -> Self {
        // CONF0 resets with the filter on at 16 cycles and the zero and limit events on
        // (0x3c10), CTRL with every unit held in reset (`regspec.txt` of the chips)
        Pcnt { units, conf: [[0x3c10, 0, 0]; 8], cnt: [0; 8], latched: [0; 8], int_raw: 0, int_ena: 0, ctrl: if units == 8 { 0x5555 } else { 0x55 },
               inputs: [[Input::default(); 4]; 8], step: [0; 8], step_at: 0, ram: RegRam::new(), words: 3, conf3: [0; 8], events: 0, per_apb, now: 0 }
    }
    /// A block whose units have a CONF3.
    pub fn with_conf3(mut self) -> Self { self.words = 4; self }
    pub fn irq(&self) -> bool { self.int_raw & self.int_ena != 0 }
    fn units(&self) -> usize { self.units as usize }
    fn held(&self, u: usize) -> bool { self.ctrl & (3 << (2 * u)) != 0 }
    /// Filter threshold of unit `u` in bus cycles, 0 when it is off.
    fn filter(&self, u: usize) -> u64 { let c = self.conf[u][0]; if c & (1 << 10) != 0 { (c & 0x3ff) as u64 * self.per_apb } else { 0 } }

    /// The filter has let the change of input `i` through: act on it.
    fn accept(&mut self, u: usize, i: usize) {
        let level = self.inputs[u][i].raw;
        self.inputs[u][i].level = level;
        if i >= 2 || self.held(u) { return; }
        let conf0 = self.conf[u][0] >> (16 + 8 * i);
        let edge = if level { conf0 >> 2 } else { conf0 } & 3;                 // POS_MODE, NEG_MODE
        let control = if self.inputs[u][i + 2].level { conf0 >> 4 } else { conf0 >> 6 } & 3;   // HCTRL_MODE, LCTRL_MODE
        match (edge, control) { (1, 0) | (2, 1) => self.step[u] += 1, (2, 0) | (1, 1) => self.step[u] -= 1, _ => {} }
    }
    /// Take the changes the filter was holding that are old enough at bus cycle `at`.
    fn settle(&mut self, at: u64) {
        for u in 0..self.units() {
            let filter = self.filter(u);
            // a level input first: an edge that came with it is counted under the new level
            for i in [2, 3, 0, 1] {
                let n = self.inputs[u][i];
                if n.raw != n.level && at.saturating_sub(n.since) >= filter { self.accept(u, i); }
            }
        }
    }
    /// Count the edges of the last moment, when `at` is another.
    fn finish_step(&mut self, at: Option<u64>) {
        if at == Some(self.step_at) { return; }
        for u in 0..self.units() { let delta = std::mem::take(&mut self.step[u]); if delta != 0 { self.count(u, delta); } }
        if let Some(at) = at { self.step_at = at; }
    }
    /// The limits unit `u` counts to, (low, high), out of its range where there is none.
    fn limits(&self, u: usize) -> (i32, i32) {
        let (high, low) = (self.conf[u][2] as i16, (self.conf[u][2] >> 16) as i16);
        (if low < 0 { low.into() } else { i32::MIN }, if high > 0 { high.into() } else { i32::MAX })
    }
    fn count(&mut self, u: usize, delta: i32) {
        let [conf0, conf1, _] = self.conf[u];
        let (low, high) = self.limits(u);
        let half = |v: u32| v as u16 as i16 as i32;
        let new = self.cnt[u] as i32 + delta;
        let (mut event, mut value) = (0u32, i32::from(new as i16));
        if new >= high && delta > 0 { value = 0; if conf0 & H_LIM != 0 { event |= 1 << 5; } }
        if new <= low && delta < 0 { value = 0; if conf0 & L_LIM != 0 { event |= 1 << 4; } }
        if conf0 & THRES0 != 0 && (new == half(conf1) || value == half(conf1)) { event |= 1 << 3; }
        if conf0 & THRES1 != 0 && (new == half(conf1 >> 16) || value == half(conf1 >> 16)) { event |= 1 << 2; }
        // zero is an event when the counter comes to it or steps over it; a limit's clearing is one too
        if conf0 & ZERO != 0 && (value == 0 || (new > 0) != (self.cnt[u] > 0) && self.cnt[u] != 0) { event |= 1 << 6; }
        // from which side it came to zero, whether by counting or cleared at a limit
        let mode = if value == 0 { u32::from(new < 0 || (new == 0 && delta > 0)) } else if event & 1 << 6 != 0 { 2 | u32::from(new < 0) } else { self.latched[u] & 3 };
        self.cnt[u] = value as i16;
        self.events += 1;
        self.latched[u] = self.latched[u] & !3 | mode;
        if event != 0 { self.latched[u] = event | mode; self.int_raw |= 1 << u; }
    }
    /// Edges on unit `u` that cannot reach a watch point.
    fn slack(&self, u: usize) -> u32 {
        if self.int_ena & (1 << u) == 0 { return 1 << 20; }
        let [conf0, conf1, _] = self.conf[u];
        let (low, high) = self.limits(u);
        let half = |v: u32| v as u16 as i16 as i32;
        let c = self.cnt[u] as i32;
        [(true, high), (true, low), (conf0 & THRES0 != 0, half(conf1)), (conf0 & THRES1 != 0, half(conf1 >> 16)), (conf0 & ZERO != 0, 0)]
            .into_iter().filter(|p| p.0).map(|p| p.1.abs_diff(c).max(1)).min().unwrap_or(1)
    }
}

impl PadDevice for Pcnt {
    fn advance(&mut self, now: u64) { self.now = now; self.settle(now); self.finish_step(None); }
    fn input(&mut self, n: u32, level: bool, When { at, .. }: When) {
        if n >= CLEAR {
            self.settle(at);
            self.finish_step(None);
            if level { self.cnt[(n - CLEAR) as usize] = 0; }
            return;
        }
        let (u, i) = (n as usize / 4, n as usize % 4);
        self.now = self.now.max(at);
        self.settle(at);
        self.finish_step(Some(at));
        let input = &mut self.inputs[u][i];
        if input.raw == level { return; }
        *input = Input { raw: level, since: at, ..*input };
        // a pulse the filter had not let through yet is gone; without a filter the change counts now
        if self.filter(u) == 0 && level != self.inputs[u][i].level { self.accept(u, i); }
    }
    fn needs(&self, n: u32) -> Option<u32> {
        if n >= CLEAR { return (n - CLEAR < u32::from(self.units)).then_some(1 << 20); }
        let (u, i) = (n as usize / 4, n as usize % 4);
        if u >= self.units() { return None; }
        // a channel that counts nothing still sees its inputs, so that setting its mode is no edge
        let counts = self.conf[u][0] >> (16 + 8 * (i % 2)) & 0xf != 0 && !self.held(u);
        Some(if counts { self.slack(u) } else { 1 << 20 })
    }
}

impl Device for Pcnt {
    fn read(&mut self, off: u32) -> u32 {
        let units = self.units();
        if off < 0x80 { self.settle(self.now); self.finish_step(None); }
        let (unit, cnt) = (4 * self.words, 4 * units as u32);
        let conf = unit * units as u32;
        match off {
            o if o < conf => if o % unit == 12 { self.conf3[(o / unit) as usize] } else { self.conf[(o / unit) as usize][(o % unit / 4) as usize] },
            o if o < conf + cnt => self.cnt[((o - conf) / 4) as usize] as u16 as u32,
            o if (conf + cnt..conf + cnt + 0x10).contains(&o) => match o - conf - cnt { 0 => self.int_raw, 4 => self.int_raw & self.int_ena, 8 => self.int_ena, _ => 0 },
            o if (conf + cnt + 0x10..conf + 2 * cnt + 0x10).contains(&o) => self.latched[((o - conf - cnt - 0x10) / 4) as usize],
            o if o == conf + 2 * cnt + 0x10 => self.ctrl,
            _ => self.ram.fallback_read(off),
        }
    }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect {
        self.settle(self.now);
        self.finish_step(None);
        let units = self.units();
        let (unit, cnt) = (4 * self.words, 4 * units as u32);
        let conf = unit * units as u32;
        match off {
            o if o < conf => if o % unit == 12 { self.conf3[(o / unit) as usize] = v } else { self.conf[(o / unit) as usize][(o % unit / 4) as usize] = v },
            o if o < conf + cnt => {}
            o if (conf + cnt..conf + cnt + 0x10).contains(&o) => match o - conf - cnt { 8 => self.int_ena = v & ((1 << units) - 1), 12 => self.int_raw &= !v, _ => {} },
            o if (conf + cnt + 0x10..conf + 2 * cnt + 0x10).contains(&o) => {}
            o if o == conf + 2 * cnt + 0x10 => { self.ctrl = v; for u in 0..units { if v & (1 << (2 * u)) != 0 { self.cnt[u] = 0; } } }
            _ => self.ram.fallback_write(off, v),
        }
        WriteEffect::NONE
    }
    fn irq_sources(&self) -> u64 { self.irq() as u64 }
    fn has_deadline(&self) -> bool { true }
    /// Bus cycles until the filter lets a change through.
    fn next_deadline(&self) -> Option<u64> {
        if self.int_ena == 0 { return None; }
        if self.step.iter().any(|&d| d != 0) { return Some(1); }     // a moment's edges, over with the next cycle
        (0..self.units()).filter(|&u| self.filter(u) != 0).flat_map(|u| self.inputs[u].iter().filter(|i| i.raw != i.level).map(move |i| (u, i.since)))
            .map(|(u, since)| (since + self.filter(u)).saturating_sub(self.now).max(1)).min()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Unit 0 of eight, released, channel 0 as `conf0` says.
    fn unit(conf0: u32, limits: (i16, i16)) -> Pcnt {
        let mut p = Pcnt::new(8, 3);
        p.write(0x00, conf0);
        p.write(0x08, limits.1 as u16 as u32 | (limits.0 as u16 as u32) << 16);
        p.write(0xb0, 1);
        p.write(0xb0, 0);
        p.write(0x88, 1);
        p
    }
    fn edge(p: &mut Pcnt, level: bool, at: u64) { p.input(0, level, When { at, ago_ps: 0 }); }
    fn pulses(p: &mut Pcnt, n: u64) { for i in 0..n { edge(p, true, 100 * i); edge(p, false, 100 * i + 50); } }

    #[test]
    fn a_limit_clears_the_counter_and_reports_itself_and_zero() {
        // ESP-IDF's pcnt_quadrature_decode_event: at -100 the events are -100 and 0
        let mut p = unit(2 << 18 | H_LIM | L_LIM | ZERO, (-100, 100));
        pulses(&mut p, 99);
        assert_eq!((p.read(0x60), p.int_raw), (-99i16 as u16 as u32, 0));
        pulses(&mut p, 1);
        assert_eq!((p.read(0x60), p.int_raw), (0, 1));
        assert_eq!(p.read(0x90), 1 << 6 | 1 << 4 | 1, "low limit, zero, from the negative side");
        p.write(0x8c, 1);
        pulses(&mut p, 1);
        assert!(!p.irq());
    }
    /// esp-hal's test_increment_on_pos_edge: no limit set, CONF0's enables off, CONF2 0.
    #[test]
    fn a_counter_without_limits_counts_through_the_whole_range() {
        let mut p = unit(1 << 18, (0, 0));
        pulses(&mut p, 2);
        assert_eq!(p.read(0x60), 2);
        pulses(&mut p, 32764);
        assert_eq!(p.read(0x60), 32766);
        pulses(&mut p, 2);
        assert_eq!(p.read(0x60), 0x8000, "and round");
        p.write(0x00, 2 << 18);
        pulses(&mut p, 1);
        assert_eq!(p.read(0x60), 0x7fff);
    }
    #[test]
    fn both_channels_count_one_step_that_can_cross_zero() {
        // ESP-IDF's pcnt_zero_cross_mode: 1 -> -1 is a crossing (POS_NEG, 3), not a stop at zero
        let mut p = unit(1 << 18 | ZERO, (-100, 100));
        pulses(&mut p, 1);
        p.write(0x00, 2 << 18 | 2 << 26 | ZERO);
        p.input(0, true, When { at: 500, ago_ps: 0 });
        p.input(1, true, When { at: 500, ago_ps: 0 });
        assert_eq!((p.read(0x60) as u16 as i16, p.int_raw, p.read(0x90) & 0x43), (-1, 1, 0x43));
    }
    #[test]
    fn the_filter_drops_a_short_pulse_and_passes_a_long_one() {
        let mut p = unit(1 << 18 | 1 << 10 | 80, (-10, 10));          // 80 APB cycles: 240 bus cycles
        edge(&mut p, true, 1000);
        edge(&mut p, false, 1239);
        edge(&mut p, true, 2000);
        p.advance(2239);
        assert_eq!(p.read(0x60), 0);
        assert_eq!(p.next_deadline(), Some(1));
        p.advance(2240);
        assert_eq!(p.read(0x60), 1);
    }
    #[test]
    fn a_held_or_paused_unit_does_not_count() {
        let mut p = unit(1 << 18, (-10, 10));
        pulses(&mut p, 3);
        p.write(0xb0, 2);
        pulses(&mut p, 3);
        assert_eq!(p.read(0x60), 3);
        p.write(0xb0, 1);
        assert_eq!(p.read(0x60), 0);
    }
}
