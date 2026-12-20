//! RMT of the classic ESP32 (soc/rmt_reg.h), transmit side: eight channels that clock out
//! "items" — two (level, duration) halves in one 32-bit word — from a shared 512-word memory
//! at +0x800, at the pace of the channel's divided clock. A zero duration ends the
//! transmission (TX_END); every TX_LIM items the threshold event lets a driver refill the
//! memory while the channel keeps going round it, which is how LED strips longer than one
//! block are driven. Finished transmissions are kept as pulse lists for the board.
//!
//! Receive, the carrier and the FIFO access registers are not modelled.
use emu_core::ClockDomain;
use esp_periph::{Device, RegRam, WriteEffect};

const CONF1_TX_START: u32 = 1 << 0;
const CONF1_MEM_RD_RST: u32 = 1 << 3;
const CONF1_TX_CONTI: u32 = 1 << 6;
const CONF1_REF_ALWAYS_ON: u32 = 1 << 17;
/// APB ticks per tick of the 1 MHz reference clock.
const REF_TICK: u64 = 80;

#[derive(Clone, Default, emu_snap::Snap)]
struct Channel {
    running: bool,
    /// item being sent, counted from the start of the channel's memory
    pos: usize,
    /// APB ticks left of the current item
    left: u64,
    /// items sent since the last threshold event
    since_threshold: u32,
    /// (level, duration in channel ticks) of what has gone out in this transmission
    pulses: Vec<(bool, u16)>,
}

#[derive(emu_snap::Snap)]
pub struct Rmt {
    regs: RegRam,
    pub mem: [u32; 512],
    pub int_raw: u32,
    pub int_ena: u32,
    ch: [Channel; 8],
    /// completed transmissions: (channel, pulses)
    pub done: Vec<(u8, Vec<(bool, u16)>)>,
    pub transmissions: u64,
    pub log: bool,
}

impl Default for Rmt { fn default() -> Self { Self::new() } }

impl Rmt {
    pub fn new() -> Self {
        let mut regs = RegRam::new();
        for n in 0..8u32 { regs.write(0x20 + 8 * n, 0x3100_0002); regs.write(0x24 + 8 * n, 0x0000_0f20); regs.write(0xd0 + 4 * n, 0x80); }
        Rmt { regs, mem: [0; 512], int_raw: 0, int_ena: 0, ch: Default::default(), done: Vec::new(), transmissions: 0, log: false }
    }
    pub fn irq(&self) -> bool { self.int_raw & self.int_ena != 0 }
    pub fn active(&self) -> bool { self.ch.iter().any(|c| c.running) }
    fn conf0(&self, n: usize) -> u32 { self.regs.read(0x20 + 8 * n as u32) }
    fn conf1(&self, n: usize) -> u32 { self.regs.read(0x24 + 8 * n as u32) }
    /// APB ticks per unit of duration on channel `n`.
    fn unit(&self, n: usize) -> u64 {
        let div = match self.conf0(n) & 0xff { 0 => 256, d => d as u64 };
        div * if self.conf1(n) & CONF1_REF_ALWAYS_ON != 0 { 1 } else { REF_TICK }
    }
    /// Items the channel's memory holds: its own block and the following `mem_size - 1`.
    fn span(&self, n: usize) -> usize { (((self.conf0(n) >> 24) & 0xf).clamp(1, 8) as usize * 64).min(512 - n * 64) }
    fn item(&self, n: usize, pos: usize) -> u32 { self.mem[n * 64 + pos % self.span(n)] }

    /// Start the item at the channel's position; false when it is the end marker.
    fn load(&mut self, n: usize) -> bool {
        let item = self.item(n, self.ch[n].pos);
        let (d0, l0, d1, l1) = ((item & 0x7fff) as u16, item & 0x8000 != 0, ((item >> 16) & 0x7fff) as u16, item & 0x8000_0000 != 0);
        if d0 == 0 { return false; }
        let unit = self.unit(n);
        let c = &mut self.ch[n];
        c.pulses.push((l0, d0));
        if d1 != 0 { c.pulses.push((l1, d1)); }
        c.left = (d0 as u64 + d1 as u64) * unit;
        // the second half being zero ends the transmission after the first
        if d1 == 0 { c.pos = usize::MAX; }
        true
    }
    fn finish(&mut self, n: usize) {
        let pulses = std::mem::take(&mut self.ch[n].pulses);
        if self.log { eprintln!("[rmt] channel {n}: {} pulses sent", pulses.len()); }
        self.done.push((n as u8, pulses));
        if self.done.len() > 64 { self.done.remove(0); }
        self.transmissions += 1;
        self.int_raw |= 1 << (3 * n);
        if self.conf1(n) & CONF1_TX_CONTI != 0 { self.ch[n].pos = 0; self.ch[n].since_threshold = 0; if !self.load(n) { self.ch[n].running = false; } }
        else { self.ch[n].running = false; }
    }
    fn start(&mut self, n: usize) {
        self.ch[n] = Channel { running: true, ..Default::default() };
        if !self.load(n) { self.finish(n); }
    }

    pub fn tick(&mut self, apb: u64) {
        for n in 0..8 {
            let mut budget = apb;
            while self.ch[n].running {
                if self.ch[n].left > budget { self.ch[n].left -= budget; break; }
                budget -= self.ch[n].left;
                if self.ch[n].pos == usize::MAX { self.finish(n); continue; }
                self.ch[n].pos += 1;
                self.ch[n].since_threshold += 1;
                let limit = self.regs.read(0xd0 + 4 * n as u32) & 0x1ff;
                if limit != 0 && self.ch[n].since_threshold >= limit { self.ch[n].since_threshold = 0; self.int_raw |= 1 << (24 + n); }
                if !self.load(n) { self.finish(n); }
            }
        }
    }
    /// APB ticks until a channel next raises an interrupt: the end of its data or its threshold.
    fn until_event(&self) -> Option<u64> {
        let mut best: Option<u64> = None;
        for n in 0..8 {
            let c = &self.ch[n];
            if !c.running { continue; }
            let limit = self.regs.read(0xd0 + 4 * n as u32) & 0x1ff;
            let (mut ticks, mut pos, mut since) = (c.left, c.pos, c.since_threshold);
            let unit = self.unit(n);
            for _ in 0..600 {
                if pos == usize::MAX { break; }
                pos += 1; since += 1;
                if limit != 0 && since >= limit { break; }
                let item = self.item(n, pos);
                let (d0, d1) = ((item & 0x7fff) as u64, ((item >> 16) & 0x7fff) as u64);
                if d0 == 0 { break; }
                ticks += (d0 + d1) * unit;
                if d1 == 0 { break; }
            }
            best = Some(best.map_or(ticks, |b| b.min(ticks)));
        }
        best
    }

    pub fn read(&self, off: u32) -> u32 {
        match off {
            0x0a0 => self.int_raw,
            0x0a4 => self.int_raw & self.int_ena,
            0x0a8 => self.int_ena,
            0x0fc => 0x1610_0000,
            0x800..=0xffc => self.mem[((off - 0x800) / 4) as usize],
            0x020..=0x05c | 0x0d0..=0x0ec => self.regs.read(off),      // CONF0 / CONF1, TX_LIM: kept and used
            _ => self.regs.fallback_read(off),
        }
    }
    pub fn write(&mut self, off: u32, v: u32) {
        match off {
            0x024 | 0x02c | 0x034 | 0x03c | 0x044 | 0x04c | 0x054 | 0x05c => {
                let n = ((off - 0x24) / 8) as usize;
                // TX_START and the memory pointer resets act when written and are not kept: they
                // read back 0. ESP-IDF's driver (v5.x, hal/esp32/include/hal/rmt_ll.h) sets
                // TX_START with a read-modify-write of CONF1 and never clears it, then resets the
                // memory pointer before the next transaction with more read-modify-writes of
                // CONF1 (`rmt_ll_tx_reset_pointer`); were TX_START kept, those would start the
                // old data again, and its TX_END would end the next transaction before it is
                // sent. That the bit clears itself is inferred from that, not from the TRM.
                self.regs.write(off, v & !(CONF1_TX_START | CONF1_MEM_RD_RST));
                if v & CONF1_MEM_RD_RST != 0 && !self.ch[n].running { self.ch[n].pos = 0; }
                if v & CONF1_TX_START != 0 && !self.ch[n].running { self.start(n); }
            }
            0x0a8 => self.int_ena = v,
            0x0ac => self.int_raw &= !v,
            0x800..=0xffc => self.mem[((off - 0x800) / 4) as usize] = v,
            0x020..=0x05c | 0x0d0..=0x0ec => self.regs.write(off, v),
            _ => self.regs.fallback_write(off, v),
        }
    }
}

impl Device for Rmt {
    fn read(&mut self, off: u32) -> u32 { Rmt::read(self, off) }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect { Rmt::write(self, off, v); WriteEffect::NONE }
    fn irq_sources(&self) -> u64 { self.irq() as u64 }
    fn clock(&self) -> Option<ClockDomain> { Some(ClockDomain::Apb) }
    fn tick(&mut self, apb: u64) { Rmt::tick(self, apb) }
    fn has_deadline(&self) -> bool { true }
    fn next_deadline(&self) -> Option<u64> { self.until_event() }
    fn debug(&mut self, on: bool) { self.log = on; }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn item(l0: bool, d0: u32, l1: bool, d1: u32) -> u32 { d0 | ((l0 as u32) << 15) | (d1 << 16) | ((l1 as u32) << 31) }

    #[test]
    fn a_transmission_takes_its_time_and_ends_at_the_zero_item() {
        let mut r = Rmt::new();
        r.write(0x20, 2 | (1 << 24));                       // divider 2, one memory block
        for i in 0..3 { r.write(0x800 + 4 * i, item(true, 32, false, 68)); }
        r.write(0x80c, 0);
        r.write(0xa8, 1);
        r.write(0x24, CONF1_TX_START | CONF1_REF_ALWAYS_ON | CONF1_MEM_RD_RST);
        assert_eq!(Device::next_deadline(&r), Some(3 * 100 * 2));
        r.tick(599);
        assert!(!r.irq() && r.active());
        r.tick(1);
        assert!(r.irq() && !r.active());
        assert_eq!(r.done[0], (0, vec![(true, 32), (false, 68), (true, 32), (false, 68), (true, 32), (false, 68)]));
        r.write(0xac, 1);
        assert!(!r.irq());
    }

    #[test]
    fn the_threshold_event_fires_while_the_channel_wraps_round_its_memory() {
        let mut r = Rmt::new();
        r.write(0x20, 1 | (1 << 24));
        for i in 0..64 { r.write(0x800 + 4 * i, item(true, 10, false, 10)); }
        r.write(0xd0, 32);                                  // threshold every 32 items
        r.write(0x24, CONF1_TX_START | CONF1_REF_ALWAYS_ON);
        r.tick(32 * 20);
        assert_eq!(r.int_raw, 1 << 24);
        // the driver refills the first half with the tail and its end marker
        r.write(0x800 + 4 * 2, 0);
        r.tick(32 * 20 + 2 * 20);
        assert_eq!(r.int_raw & 1, 1, "wrapped to item 0, sent two more, ended at the marker");
        assert_eq!(r.done[0].1.len(), 2 * 66);
    }

    #[test]
    fn tx_start_is_not_kept_so_a_pointer_reset_starts_nothing() {
        let mut r = Rmt::new();
        r.write(0x20, 1 | (1 << 24));
        r.write(0x800, item(true, 10, false, 10));
        r.write(0x804, 0);
        r.write(0xa8, 1);
        r.write(0x24, r.read(0x24) | CONF1_TX_START | CONF1_REF_ALWAYS_ON);
        r.tick(20);
        assert_eq!(r.transmissions, 1);
        r.write(0xac, 1);
        assert_eq!(r.read(0x24) & CONF1_TX_START, 0, "reads back 0");
        // rmt_ll_tx_reset_pointer: read-modify-writes of CONF1 while the next items are encoded
        r.write(0x24, r.read(0x24) | CONF1_MEM_RD_RST);
        r.write(0x24, r.read(0x24) & !CONF1_MEM_RD_RST);
        r.tick(100);
        assert!(!r.active() && !r.irq() && r.transmissions == 1);
    }
}
