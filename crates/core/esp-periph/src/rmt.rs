//! RMT of the ESP32-S3 and later: transmitters that clock symbols (two level and duration halves in
//! a word) out of a shared memory, and receivers that write the levels of a pad into it (ESP-IDF
//! `rmt_reg.h`, `rmt_struct.h`). The register map is the S3's; `rmt_compact` maps the C3's onto it.
//!
//! `Receiver` is the receive side for every chip, the classic ESP32's included (`esp32::rmt`): an
//! edge starts it, each further one ends a half with the time since the last, and a level that
//! lasts IDLE_THRES ends the reception with a half of duration 0. The filter drops pulses shorter
//! than its threshold; carrier removal drops the low gaps of a carrier.
//!
//! A channel with DMA (DMA_ACCESS_EN: the S3's channels 3 and 7) takes its symbols from the bus and
//! hands them to it (`dma_room`, `dma_symbols`, `dma_received`), its memory a FIFO.
//!
//! The unit's clock is a source over 1 + DIV_NUM + DIV_A / DIV_B, as the clock sections of the TRMs
//! have it (C5 42.3.3; the S3's RMT_SYS_CONF_REG) and ESP-IDF's `rmt_ll_set_group_clock_src` sets it; some register
//! descriptions name A and B the other way round. SYS_CONF holds it on the S3 and C3, a register of
//! the chip's clock block on the C6, C5, P4 and S31 (`set_group_clock`).
//!
//! Known discrepancies: the state of a transmitter in STATUS is 2 or 0, not the machine's.
use crate::device::{Device, WriteEffect};
use crate::fabric::{Edge, PadDevice, When};
use crate::regram::RegRam;
use emu_core::ClockDomain;
use std::collections::VecDeque;

/// How a receiver is set up, times in bus cycles.
#[derive(Clone, Copy, Default)]
pub struct RxConfig {
    /// a tick of the channel, and the ticks that end a reception
    pub unit: u64, pub idle: u64,
    /// the shortest pulse taken, and the longest low gap of a carrier
    pub filter: u64, pub carrier_gap: u64,
    /// words of memory, whether to go round them, and the words between two threshold events
    pub span: usize, pub wrap: bool, pub limit: u32,
}
/// What a receiver did: a word for its memory, a threshold, the end, no room for a word.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RxEvent { Word(usize, u32), Threshold, End, Full }

#[derive(Clone, Default, emu_snap::Snap)]
pub struct Receiver {
    pub on: bool,
    /// a reception is under way
    pub busy: bool,
    /// a reception has ended; the next begins when RX_EN is set anew
    ended: bool,
    /// the level behind the filter and since when, the pad's and since when
    level: bool, since: u64, raw: bool, raw_at: u64,
    half: Option<(bool, u32)>,
    /// words written since the pointer was reset, and since the last threshold event
    pub written: usize, since_limit: u32,
}
impl Receiver {
    pub fn reset_pointer(&mut self) { self.written = 0; self.since_limit = 0; }
    pub fn enable(&mut self, on: bool) { if on != self.on { self.on = on; self.busy = false; self.ended = false; self.half = None; self.level = self.raw; } }
    /// The pad went to `level` at bus cycle `at`.
    pub fn edge(&mut self, level: bool, at: u64, c: &RxConfig, out: &mut Vec<RxEvent>) {
        self.settle(at, c, out);
        self.raw = level;
        self.raw_at = at;
        if self.hold(c) == 0 { self.settle(at, c, out); }
    }
    /// How long a change has to last to count.
    fn hold(&self, c: &RxConfig) -> u64 { if self.raw { c.filter } else { c.filter.max(c.carrier_gap) } }
    /// When something happens without a further edge.
    pub fn due(&self, c: &RxConfig) -> Option<u64> {
        let change = (self.raw != self.level && self.on).then(|| self.raw_at + self.hold(c));
        let end = (self.on && self.busy).then(|| self.since + c.idle * c.unit);
        change.into_iter().chain(end).min()
    }
    /// Take what is due up to bus cycle `now`.
    pub fn settle(&mut self, now: u64, c: &RxConfig, out: &mut Vec<RxEvent>) {
        if !self.on { self.level = self.raw; self.since = self.raw_at; return; }
        let end = self.since + c.idle * c.unit;
        if self.busy && end <= now && (self.raw == self.level || self.raw_at >= end) {
            let (first, last) = (self.half.take(), (self.level, 0));
            self.word(first.unwrap_or(last), if first.is_some() { last } else { (false, 0) }, c, out);
            // "stops receiving data, returns to idle state" (C6 TRM 37.3.5.1); that a further edge does
            // not start it again is what esp-hal's test rmt_loopback_end_marker_field2 shows, where a
            // pulse follows the end before the driver clears RX_EN (4ea7589f, hil-test/src/bin/rmt.rs#L938)
            (self.busy, self.ended) = (false, true);
            out.push(RxEvent::End);
        }
        if self.raw != self.level && self.raw_at + self.hold(c) <= now {
            if self.busy {
                let half = (self.level, ((self.raw_at - self.since) / c.unit.max(1)).clamp(1, 0x7fff) as u32);
                match self.half.take() { None => self.half = Some(half), Some(first) => self.word(first, half, c, out) }
            }
            self.busy = !self.ended;
            self.level = self.raw;
            self.since = self.raw_at;
        }
    }
    fn word(&mut self, a: (bool, u32), b: (bool, u32), c: &RxConfig, out: &mut Vec<RxEvent>) {
        if self.written >= c.span && !c.wrap { out.push(RxEvent::Full); return; }
        out.push(RxEvent::Word(self.written % c.span.max(1), a.1 | u32::from(a.0) << 15 | b.1 << 16 | u32::from(b.0) << 31));
        self.written += 1;
        self.since_limit += 1;
        if c.limit != 0 && self.since_limit >= c.limit { self.since_limit = 0; out.push(RxEvent::Threshold); }
    }
    /// The writer's place in the channel's memory.
    pub fn offset(&self, c: &RxConfig) -> usize { if c.wrap { self.written % c.span.max(1) } else { self.written.min(c.span) } }
}

// ------------------------------------------------------------------ transmitters
pub const RMT_MEM_WORDS: usize = 48;
#[derive(Clone, Default, emu_snap::Snap)]
pub struct RmtTxCh {
    pub conf0: u32, pub tx_lim: u32, pub carrier: u32,
    pub running: bool, pub rd: usize, pub since_thr: u32, pub wr: usize,
    pub mem_empty: bool,
    /// An end marker has been decoded; any preceding pulse must finish first.
    end_pending: bool,
    loop_count: u32,
    pub acc_cycles: i64,
    pub bits: Vec<bool>,
    /// the output, and the levels it goes to at which bus cycle
    level: bool, plan: VecDeque<(u64, bool, Option<(u64, u64)>)>,
    /// the carrier chopping the level at `chop_level`: its next edge, high and low times
    chop: Option<(u64, u64, u64)>, chop_level: bool,
    /// symbols the DMA brought and those of them sent in this lap of a continuous transmission,
    /// which are sent again in the next (a lap longer than the channel's memory too, a guess:
    /// ESP-IDF's test "rmt finite loop transaction" counts such laps); TX_START waiting for the other channels of TX_SIM
    fifo: VecDeque<u32>, lap: Vec<u32>, armed: bool,
}
impl RmtTxCh {
    /// STATUS.MEM_RADDR_EX within the channel's memory: the code the transmitter reads next. After
    /// the end it is one past the code with the end marker: esp-hal's driver takes any other
    /// address for an underrun (esp-hal e985953b, src/rmt/writer.rs#L104-L123), and its tests pass
    /// on the chips. While running it is the code after the one being sent.
    fn read_offset(&self) -> usize {
        let span = (self.conf0 >> 16 & 0xf).max(1) as usize * RMT_MEM_WORDS;
        if self.conf0 & (1 << 3 | 1 << 4) != 0 { self.rd % span } else { self.rd.min(span) }
    }
    /// (high, low) times of the carrier (CARRIER_EN), its ticks those of the unit's clock.
    fn carrier_times(&self, clock: f64) -> Option<(u64, u64)> {
        let time = |ticks: u32| ((f64::from(ticks) + 1.0) * clock) as u64;
        (self.conf0 & (1 << 21) != 0).then(|| (time(self.carrier >> 16), time(self.carrier & 0xffff))).filter(|&(h, l)| h > 0 && l > 0)
    }
    /// The idle level (IDLE_OUT_LV 5) from `at` on, with the carrier unless CARRIER_EFF_EN (20)
    /// keeps that to the data.
    fn idle(&self, at: u64, clock: f64) -> (u64, bool, Option<(u64, u64)>) {
        let level = self.conf0 & (1 << 5) != 0;
        (at, level, self.carrier_times(clock).filter(|_| self.conf0 & (1 << 20) == 0 && level == (self.conf0 & (1 << 22) != 0)))
    }
    /// The output's next change up to `now`: from the plan, or the carrier's.
    fn next_level(&mut self, now: u64) -> Option<(u64, bool)> {
        next_level(&mut self.plan, &mut self.chop, &mut self.chop_level, &mut self.level, now)
    }
}
/// The next change of a transmitter's output `level` up to `now`: a half of the plan (its start,
/// its level, the high and low times of a carrier that chops it), or an edge of the carrier.
#[allow(clippy::type_complexity)]
pub fn next_level(plan: &mut VecDeque<(u64, bool, Option<(u64, u64)>)>, chop: &mut Option<(u64, u64, u64)>, chop_level: &mut bool, level: &mut bool, now: u64) -> Option<(u64, bool)> {
    loop {
        let half = plan.front().map_or(u64::MAX, |p| p.0);
        if let Some((at, on, off)) = *chop {
            if at < half {
                if at > now { return None; }
                *level = !*level;
                *chop = Some((at + if *level == *chop_level { on } else { off }, on, off));
                return Some((at, *level));
            }
        }
        if half > now || plan.is_empty() { return None; }
        let (at, to, carrier) = plan.pop_front()?;
        *chop = carrier.map(|(on, off)| (at + on, on, off));
        *chop_level = to;
        if to != *level { *level = to; return Some((at, to)); }
    }
}
/// Pass over the whole carrier cycles up to `now` of an output whose edges nobody asks for.
pub fn skip_carrier(plan: &VecDeque<(u64, bool, Option<(u64, u64)>)>, chop: &mut Option<(u64, u64, u64)>, now: u64) {
    if let Some((at, on, off)) = chop {
        let end = plan.front().map_or(now, |p| p.0.min(now));
        *at += end.saturating_sub(*at) / (*on + *off) * (*on + *off);
    }
}
/// The unit's fractional divider: NUM + 1 + A / B, a B of 0 taken as no fraction.
fn divisor(num: u32, a: u32, b: u32) -> f64 { f64::from(num) + 1.0 + if b != 0 { f64::from(a) / f64::from(b) } else { 0.0 } }

#[derive(emu_snap::Snap)]
pub struct Rmt {
    pub ch: [RmtTxCh; 4],
    pub mem: [u32; RMT_MEM_WORDS * 8],
    pub int_raw: u32, pub int_ena: u32, pub sys_conf: u32,
    ram: RegRam,
    /// completed transmissions: (channel, bits)
    pub done: Vec<(usize, Vec<bool>)>,
    pub tx_count: u64,
    cpu_hz: u64,
    running: u8,
    pub rx: [Receiver; 4],
    /// RX_LIM and the carrier removal thresholds, CONF0 and CONF1 of the receivers
    rx_regs: [[u32; 4]; 4],
    /// the memory block of receiver 0, half of all: 4 on the S3, 2 on the C3
    rx_block: usize,
    /// bus cycles so far, the edges of the outputs followed
    now: u64, followed: u8, edges: Vec<Edge>,
    /// symbols for the DMA, and whether the reception ended with them; TX_SIM
    dma_rx: (Vec<u32>, bool), tx_sim: u32,
    /// the unit's clock when it is selected outside (`None`: by SYS_CONF)
    clock_hz: Option<f64>,
}
impl Rmt {
    pub fn new(cpu_hz: u64) -> Self { Rmt { running: 0, cpu_hz, rx: Default::default(), rx_regs: [[0x317f_ff02, 0x01e8, 0, 0x80]; 4], rx_block: 4, now: 0, followed: 0, edges: Vec::new(), dma_rx: (Vec::new(), false), tx_sim: 0, clock_hz: None, ch: Default::default(), mem: [0; RMT_MEM_WORDS * 8], int_raw: 0, int_ena: 0, sys_conf: 0, ram: RegRam::new(), done: Vec::new(), tx_count: 0 } }
    /// With the receivers' memory from block `rx_block` on.
    pub fn with_rx_block(mut self, rx_block: usize) -> Self { self.rx_block = rx_block; self }
    /// The unit needs its clock: a transmitter runs, an output has yet to change (the idle level
    /// after a stop, a carrier that goes on), or a receiver is on.
    pub fn is_running(&self) -> bool { self.running != 0 || self.ch.iter().any(|c| !c.plan.is_empty() || c.chop.is_some()) || self.rx.iter().any(|r| r.on) }
    /// The chip's clock block gives the unit `source_hz` over `num` + 1 + `a` / `b`. (A source that
    /// is off is not modelled: the unit then goes on as it was.)
    pub fn set_group_clock(&mut self, source_hz: u64, num: u32, a: u32, b: u32) { if source_hz != 0 { self.clock_hz = Some(source_hz as f64 / divisor(num, a, b)); } }
    /// A write to the clock register of the P4 (HP_SYS_CLKRST_PERI_CLK_CTRL22) or the S31 (..RMT_CTRL0):
    /// RMT_CLK_SRC_SEL [4:3] (0 XTAL, 1 RC_FAST, 2 the PLL's 80 MHz), RMT_CLK_EN 5, RMT_CLK_DIV_NUM
    /// [13:6], _NUMERATOR [21:14], _DENOMINATOR [29:22] (`rmt_ll_set_group_clock_src`).
    pub fn set_hp_clock(&mut self, v: u32) {
        let source = if v & 1 << 5 == 0 { 0 } else { match v >> 3 & 3 { 0 => crate::XTAL_HZ, 1 => 17_500_000, 2 => 80_000_000, _ => 0 } };
        self.set_group_clock(source, v >> 6 & 0xff, v >> 14 & 0xff, v >> 22 & 0xff);
    }
    /// Bus cycles of one tick of the unit's clock: SYS_CONF's SCLK_SEL (1 APB, 2 RC_FAST, 3 XTAL)
    /// over SCLK_DIV_NUM (11:4) + 1 + SCLK_DIV_A (17:12) / SCLK_DIV_B (23:18).
    fn clock_cycles(&self) -> f64 {
        let c = self.sys_conf;
        let hz = self.clock_hz.unwrap_or_else(|| match c >> 24 & 3 { 2 => 17_500_000, 3 => crate::XTAL_HZ, _ => crate::APB_HZ } as f64 / divisor(c >> 4 & 0xff, c >> 12 & 0x3f, c >> 18 & 0x3f));
        self.cpu_hz as f64 / hz
    }
    fn channel_cycles(&self, conf: u32, shift: u32) -> u64 { (self.clock_cycles() * match conf >> shift & 0xff { 0 => 256.0, d => f64::from(d) }).round().max(1.0) as u64 }
    pub(crate) fn rx_config(&self, n: usize) -> RxConfig {
        let [conf0, conf1, limit, carrier] = self.rx_regs[n];
        let clock = self.clock_cycles();
        RxConfig { unit: self.channel_cycles(conf0, 0), idle: (conf0 >> 8 & 0x7fff) as u64,
                   filter: if conf1 & 1 << 4 != 0 { ((conf1 >> 5 & 0xff) as f64 * clock) as u64 } else { 0 },
                   carrier_gap: if conf0 & 1 << 28 != 0 { ((carrier & 0xffff) as f64 + 1.0) as u64 * self.channel_cycles(conf0, 0) } else { 0 },
                   // through the DMA the memory never fills
                   span: if n == 3 && conf0 & 1 << 23 != 0 { usize::MAX } else { ((conf0 >> 24 & 0xf).max(1) as usize * RMT_MEM_WORDS).min(RMT_MEM_WORDS * (self.rx_block - n)) }, wrap: conf1 & 1 << 13 != 0, limit: limit & 0x1ff }
    }
    /// The words the DMA can bring to transmitter 3 now, when it takes its symbols from it.
    pub fn dma_room(&self) -> Option<usize> {
        let c = &self.ch[3];
        (c.conf0 & 1 << 25 != 0).then(|| ((c.conf0 >> 16 & 0xf).max(1) as usize * RMT_MEM_WORDS).saturating_sub(c.fifo.len())).filter(|&n| n > 0)
    }
    pub fn dma_symbols(&mut self, words: impl IntoIterator<Item = u32>) { self.ch[3].fifo.extend(words); }
    /// What receiver 3 (channel 7) has for the DMA: symbols, and whether the reception is over.
    pub fn dma_received(&mut self) -> Option<(Vec<u32>, bool)> { (!self.dma_rx.0.is_empty() || self.dma_rx.1).then(|| std::mem::take(&mut self.dma_rx)) }
    fn start(&mut self, n: usize) {
        let now = &mut self.ch[n];
        now.armed = false;
        now.running = true; now.rd = 0; now.mem_empty = false; now.end_pending = false; now.since_thr = 0; now.acc_cycles = 0; now.bits.clear(); now.loop_count = 0; now.plan.clear();
        self.running |= 1 << n;
    }
    pub(crate) fn rx_events(&mut self, n: usize, events: Vec<RxEvent>) {
        let base = (self.rx_block + n) * RMT_MEM_WORDS;
        if n == 3 && self.rx_regs[n][0] & 1 << 23 != 0 {
            for e in &events { match e { RxEvent::Word(_, w) => self.dma_rx.0.push(*w), RxEvent::End => { self.dma_rx.1 = true; self.int_raw |= 1 << 19; } _ => {} } }
            return;
        }
        for e in events {
            match e { RxEvent::Word(i, w) => self.mem[base + i] = w, RxEvent::Threshold => self.int_raw |= 1 << (24 + n), RxEvent::End => self.int_raw |= 1 << (16 + n), RxEvent::Full => self.int_raw |= 1 << (20 + n) }
        }
    }
    pub fn irq(&self) -> bool { self.int_raw & self.int_ena != 0 }
    pub fn read(&self, off: u32) -> u32 {
        match off {
            // TX_START / MEM_RD_RST / APB_MEM_RST / TX_STOP / AFIFO_RST / CONF_UPDATE are self-clearing command bits: they read as 0
            0x20..=0x2c => { let c = &self.ch[((off - 0x20) / 4) as usize]; c.conf0 & !(1 << 0) & !(1 << 1) & !(1 << 2) & !(1 << 7) & !(1 << 23) & !(1 << 24) }
            0x50..=0x5c => {
                let n = ((off - 0x50) / 4) as usize; let c = &self.ch[n];
                (n * RMT_MEM_WORDS + c.read_offset()) as u32 | ((c.wr as u32 + (n as u32) * 48) << 11) | ((c.mem_empty as u32) << 25) | if c.running { 2 << 22 } else { 0 }
            }
            0x70 => self.int_raw, 0x74 => self.int_raw & self.int_ena, 0x78 => self.int_ena,
            0x80..=0x8c => self.ch[((off - 0x80) / 4) as usize].carrier,
            0xa0..=0xac => self.ch[((off - 0xa0) / 4) as usize].tx_lim,
            0x30..=0x4c => { let (n, k) = ((off - 0x30) as usize / 8, (off as usize / 4) % 2); self.rx_regs[n][k] }
            0x60..=0x6c => {
                let n = ((off - 0x60) / 4) as usize;
                ((self.rx_block + n) * RMT_MEM_WORDS + self.rx[n].offset(&self.rx_config(n))) as u32 | u32::from(self.rx[n].busy) << 22
            }
            0x90..=0x9c => self.rx_regs[((off - 0x90) / 4) as usize][3],
            0xb0..=0xbc => self.rx_regs[((off - 0xb0) / 4) as usize][2],
            0xc0 => self.sys_conf, 0xc4 => self.tx_sim, 0xcc => 0x2101271,
            0x800..=0xdfc => self.mem[((off - 0x800) / 4) as usize],
            _ => self.ram.fallback_read(off),
        }
    }
    pub fn write(&mut self, off: u32, v: u32) {
        match off {
            0x0..=0xc => { let n = ((off) / 4) as usize; let c = &mut self.ch[n]; if c.wr < RMT_MEM_WORDS { self.mem[n * RMT_MEM_WORDS + c.wr] = v; c.wr += 1; } }
            0x20..=0x2c => {
                let n = ((off - 0x20) / 4) as usize;
                let clock = self.clock_cycles();
                let c = &mut self.ch[n];
                c.conf0 = v & !(1 << 7);   // TX_STOP is a command, not state: a read-modify-write after a stop must not stop the next start
                if v & (1 << 2) != 0 { c.wr = 0; }                          // APB_MEM_RST
                if v & (1 << 23) != 0 { c.fifo.clear(); c.lap.clear(); }    // AFIFO_RST
                if v & (1 << 1) != 0 { c.rd = 0; c.mem_empty = false; c.end_pending = false; }      // MEM_RD_RST
                // TX_STOP, and the idle level (IDLE_OUT_EN 6, IDLE_OUT_LV 5) while nothing is sent
                if v & (1 << 7) != 0 { c.running = false; c.armed = false; c.plan.clear(); c.chop = None; }
                if !c.running && v & (1 << 6) != 0 { let level = v & (1 << 5) != 0; if c.plan.is_empty() && c.level != level { let idle = c.idle(self.now, clock); c.plan.push_back(idle); } }
                self.running = (self.running & !(1 << n)) | ((c.running as u8) << n);
                if v & (1 << 0) != 0 {                                      // TX_START
                    // with TX_SIM_EN (4) the channels it selects (3:0) start together, once the last is told to
                    let group = self.tx_sim & 0xf;
                    if self.tx_sim & 1 << 4 != 0 && group & 1 << n != 0 {
                        self.ch[n].armed = true;
                        if (0..4).all(|k| group & 1 << k == 0 || self.ch[k].armed) { for k in 0..4 { if group & 1 << k != 0 { self.start(k); } } }
                    } else { self.start(n); }
                }
            }
            0x30..=0x4c => {
                let (n, k) = ((off - 0x30) as usize / 8, (off as usize / 4) % 2);
                if k == 0 { self.rx_regs[n][0] = v; return; }
                // MEM_WR_RST, APB_MEM_RST, AFIFO_RST, CONF_UPDATE act when written
                self.rx_regs[n][1] = v & !(1 << 1 | 1 << 2 | 1 << 14 | 1 << 15);
                if v & 1 << 1 != 0 { self.rx[n].reset_pointer(); }
                self.rx[n].enable(v & 1 != 0);
            }
            0x90..=0x9c => self.rx_regs[((off - 0x90) / 4) as usize][3] = v,
            0xb0..=0xbc => self.rx_regs[((off - 0xb0) / 4) as usize][2] = v,
            0x78 => self.int_ena = v, 0x7c => self.int_raw &= !v,
            0x80..=0x8c => self.ch[((off - 0x80) / 4) as usize].carrier = v,
            0xa0..=0xac => { let c = &mut self.ch[((off - 0xa0) / 4) as usize]; c.tx_lim = v & !(1 << 20); if v & (1 << 20) != 0 { c.loop_count = 0; } },
            0xc0 => self.sys_conf = v,
            0xc4 => self.tx_sim = v & 0x1f,
            0x800..=0xdfc => self.mem[((off - 0x800) / 4) as usize] = v,
            _ => self.ram.fallback_write(off, v),
        }
    }
    /// Advance transmitters by CPU cycles; symbols are consumed at their programmed duration.
    pub fn tick(&mut self, cycles: u64) {
        self.now += cycles;
        if !self.is_running() && self.ch.iter().all(|c| c.plan.is_empty() && c.chop.is_none()) { return; }
        let clock = self.clock_cycles();
        for n in 0..4 {
            let c = &mut self.ch[n];
            if !c.running { continue; }
            c.acc_cycles += cycles as i64;
            let cycles_per_tick = ((clock * match c.conf0 >> 8 & 0xff { 0 => 256.0, d => f64::from(d) }).round() as i64).max(1);
            let carrier = c.carrier_times(clock);
            let mem_words = (((c.conf0 >> 16) & 0xf).max(1) as usize) * RMT_MEM_WORDS;
            let base = n * RMT_MEM_WORDS;
            let mut guard = 0;
            while (c.acc_cycles > 0 || (c.acc_cycles == 0 && c.end_pending)) && guard < 4096 {
                guard += 1;
                if c.end_pending {
                    c.end_pending = false;
                    if c.conf0 & (1 << 3) != 0 {
                        let progressed = c.rd != 0;
                        // Continuous output is not a completed WS2812 frame. Retain only
                        // the current lap, so a buzzer cannot accumulate host memory.
                        c.bits.clear();
                        c.rd = 0;
                        for sym in c.lap.drain(..).rev() { c.fifo.push_front(sym); }
                        if c.tx_lim & (1 << 19) != 0 {
                            c.loop_count += 1;
                            if c.loop_count >= ((c.tx_lim >> 9) & 0x3ff).max(1) {
                                self.int_raw |= 1 << (12 + n); // TX_LOOP
                                c.loop_count = 0;
                                if c.tx_lim & (1 << 21) != 0 { c.running = false; break; }
                            }
                        }
                        if !progressed { c.acc_cycles = 0; break; }
                        continue;
                    }
                    c.running = false;
                    if c.conf0 & (1 << 6) != 0 { let idle = c.idle(self.now - c.acc_cycles as u64, clock); c.plan.push_back(idle); }
                    self.int_raw |= 1 << n;
                    self.tx_count += 1;
                    self.done.push((n, std::mem::take(&mut c.bits)));
                    break;
                }
                let dma = c.conf0 & (1 << 25) != 0 && n == 3;
                if dma && c.fifo.is_empty() { c.acc_cycles = 0; break; }
                // No-wrap exhaustion is an empty-memory error, not an end marker
                // (S3 TRM 37.4). Invalid block allocations must not index host RAM.
                let repeats = c.conf0 & ((1 << 3) | (1 << 4)) != 0; // continuous or wrap TX
                if !dma && (mem_words > self.mem.len() - base || (c.rd >= mem_words && !repeats)) {
                    c.running = false;
                    c.mem_empty = true;
                    self.int_raw |= 1 << (4 + n);
                    break;
                }
                if c.rd != 0 && c.rd.is_multiple_of(mem_words) && c.conf0 & (1 << 3) != 0 { c.bits.clear(); }
                let sym = if dma { let sym = c.fifo.pop_front().unwrap_or(0); if c.conf0 & 1 << 3 != 0 { c.lap.push(sym); } sym } else { self.mem[base + (c.rd % mem_words)] };
                let (d0, l0, d1, l1) = ((sym & 0x7fff) as i64, sym & 0x8000 != 0, ((sym >> 16) & 0x7fff) as i64, sym & 0x8000_0000 != 0);
                if d0 == 0 { // end marker
                    if c.conf0 & (1 << 3) == 0 { c.rd += 1; }   // read as well; a continuous one starts again
                    c.end_pending = true;
                    continue;
                }
                // decode WS2812 bit: compare high vs low durations
                let high = if l0 { d0 } else { 0 } + if l1 { d1 } else { 0 };
                let low = if !l0 { d0 } else { 0 } + if !l1 { d1 } else { 0 };
                c.bits.push(high > low);
                let mut at = self.now - c.acc_cycles as u64;
                for (level, d) in [(l0, d0), (l1, d1)] {
                    if d == 0 { continue; }
                    let len = (d * cycles_per_tick) as u64;
                    // CARRIER_EN: the half at the carrier's level is chopped
                    c.plan.push_back((at, level, carrier.filter(|_| level == (c.conf0 & (1 << 22) != 0))));
                    at += len;
                }
                c.acc_cycles -= (d0 + d1) * cycles_per_tick;
                c.rd += 1;
                c.since_thr += 1;
                if c.tx_lim & 0x1ff != 0 && c.since_thr >= c.tx_lim & 0x1ff { c.since_thr = 0; self.int_raw |= 1 << (8 + n); }   // TX_THR_EVENT
                c.end_pending = d1 == 0;
            }
            if !c.running { self.running &= !(1 << n); }
        }
        for n in 0..4 {
            if self.followed & 1 << n == 0 { let c = &mut self.ch[n]; skip_carrier(&c.plan, &mut c.chop, self.now); }
            while let Some((at, level)) = self.ch[n].next_level(self.now) {
                if self.followed & 1 << n != 0 && self.edges.len() < crate::fabric::MAX_EDGES { self.edges.push(Edge { ago_ps: ((self.now - at) as u128 * 1_000_000_000_000 / self.cpu_hz as u128) as u64, out: n as u32, level }); }
            }
        }
        self.edges.sort_by_key(|e| std::cmp::Reverse(e.ago_ps));
    }
    /// Bus cycles until something happens an interrupt or a follower waits for.
    fn cycles_until(&self) -> Option<u64> {
        let rx = (0..4).filter(|&n| self.rx[n].on).filter_map(|n| self.rx[n].due(&self.rx_config(n))).map(|due| due.saturating_sub(self.now).max(1));
        let tx = (0..4).filter(|&n| self.ch[n].running || self.followed & 1 << n != 0).filter_map(|n| {
            let c = &self.ch[n];
            let edge = c.plan.front().map(|p| p.0).into_iter().chain(c.chop.map(|k| k.0)).min().map(|at| at.saturating_sub(self.now).max(1));
            if self.followed & 1 << n != 0 && edge.is_some() { edge.map(|at| at.max(self.cpu_hz / 1_000_000 * crate::fabric::HOLD_PS / 1_000_000)) } else if c.conf0 & (1 << 25) != 0 && n == 3 && c.fifo.is_empty() && !c.end_pending { None } else { self.ch[n].running.then(|| (-self.ch[n].acc_cycles).max(1) as u64) }
        });
        rx.chain(tx).min()
    }
}

impl PadDevice for Rmt {
    fn level(&self, out: u32) -> bool { self.ch[out as usize].level }
    fn follow(&mut self, out: u32, every: Option<u32>) { self.followed = self.followed & !(1 << out) | u8::from(every.is_some()) << out; }
    fn edges(&mut self) -> Option<&mut Vec<Edge>> { Some(&mut self.edges) }
    fn input(&mut self, n: u32, level: bool, when: When) {
        let n = n as usize;
        let c = self.rx_config(n);
        let at = self.now - ((when.ago_ps as u128 * self.cpu_hz as u128 / 1_000_000_000_000) as u64).min(self.now);
        let mut events = Vec::new();
        self.rx[n].edge(level, at, &c, &mut events);
        self.rx_events(n, events);
    }
    fn needs(&self, n: u32) -> Option<u32> { Some(if self.rx[n as usize].on { 1 } else { 1 << 20 }) }
    /// What a receiver takes from the time without an edge: only now is it known that there was none.
    fn advance(&mut self, _now: u64) {
        for n in 0..4 {
            if !self.rx[n].on { continue; }
            let c = self.rx_config(n);
            if self.rx[n].due(&c).is_some_and(|due| due <= self.now) { let mut events = Vec::new(); self.rx[n].settle(self.now, &c, &mut events); self.rx_events(n, events); }
        }
    }
}

impl Device for Rmt {
    fn read(&mut self, off: u32) -> u32 { Rmt::read(self, off) }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect { Rmt::write(self, off, v); WriteEffect::NONE }
    fn irq_sources(&self) -> u64 { self.irq() as u64 }
    fn clock(&self) -> Option<ClockDomain> { Some(ClockDomain::Cpu) }
    fn tick(&mut self, cycles: u64) { Rmt::tick(self, cycles) }
    fn has_deadline(&self) -> bool { true }
    fn next_deadline(&self) -> Option<u64> { self.cycles_until() }
}

#[cfg(test)]
mod tx_stop_tests {
    use super::*;
    /// The three ends esp-hal's `RmtWriter::finish` knows: an end marker of its own, one in the last
    /// code's second half, and one that a transmission round its memory comes to.
    #[test]
    fn the_read_address_ends_one_past_the_end_marker() {
        let code = |h: u32, l: u32| 1 << 15 | h | l << 16;
        for (n, codes, wrap, end) in [(0, 23, 0, 24), (1, 47, 1 << 4, 0), (3, 60, 1 << 4, 13)] {
            let mut r = Rmt::new(80_000_000);
            r.write(0xc0, 1 << 24);
            for i in 0..codes.min(48) { r.write(0x800 + 4 * (48 * n + i), code(10, 10)); }
            r.write(0x20 + 4 * n, 1 << 16 | 1 << 8 | wrap | 1);
            if codes > 48 { r.tick(20 * 30); r.write(0x800 + 4 * (48 * n + codes - 48), 0); } else { r.write(0x800 + 4 * (48 * n + codes), 0); }
            r.tick(20 * 100);
            assert_eq!((r.int_raw >> n & 1, r.read(0x50 + 4 * n) & 0x1ff), (1, 48 * n + end), "{codes} codes");
        }
        let mut r = Rmt::new(80_000_000);
        for i in 0..5 { r.write(0x800 + 4 * i, code(10, if i == 4 { 0 } else { 10 })); }
        r.write(0x20, 1 << 16 | 1 << 8 | 1);
        r.tick(20 * 100);
        assert_eq!(r.read(0x50) & 0x1ff, 5, "the marker in the last code");
    }
    /// S3 TRM, RMT_SYS_CONF_REG: rmt_sclk is the source over DIV_NUM + 1 + DIV_A / DIV_B.
    #[test]
    fn the_unit_clock_divides_by_num_a_and_b() {
        let mut r = Rmt::new(240_000_000);
        r.write(0xc0, 1 << 24 | 3 << 4 | 1 << 12 | 2 << 18);        // 80 MHz / 4.5
        assert!((r.clock_cycles() - 13.5).abs() < 1e-9);
        r.set_group_clock(40_000_000, 1, 1, 2);                     // the clock block's: 40 MHz / 2.5
        assert!((r.clock_cycles() - 15.0).abs() < 1e-9);
    }
    #[test]
    fn running_mask_tracks_stop_and_completion_on_each_channel() {
        let mut r = Rmt::new(160_000_000);
        assert!(!r.is_running());
        for n in 0..4 {
            r.write(0x20 + n * 4, 1);
            r.write(0x20 + ((n + 1) % 4) * 4, 1);
            r.write(0x20 + n * 4, 1 << 7);
            assert!(r.is_running());
            r.tick(1);
            assert!(!r.is_running());
            assert!(!r.ch.iter().any(|c| c.running));
            assert_eq!(r.done.pop().unwrap().0, ((n + 1) % 4) as usize);
        }
    }
    /// The IDF 4.4 legacy driver stops a channel (TX_STOP = 1) and later starts it with a
    /// read-modify-write of CONF0: the stop must not come back and cancel the start.
    #[test]
    fn tx_stop_is_a_command_not_state() {
        let mut r = Rmt::new(240_000_000);
        r.write(0x20, 1 << 7);                    // stop
        assert_eq!(r.read(0x20) & (1 << 7), 0);
        let v = r.read(0x20) | 1;                 // RMW start
        r.write(0x20, v);
        assert!(r.ch[0].running);
    }
}
