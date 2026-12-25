use crate::{Device, RegRam, Rmt, WriteEffect};
use emu_core::ClockDomain;

/// The C3/C6 RMT: the S3's transmitter IP with two TX and two RX channels on a compacted register
/// map. The TX channels' CONF0 bits and the interrupt bits the model raises (TX_END n, TX_THR
/// 8+n) are the same, so this only maps offsets onto the shared model, and the receivers' interrupt
/// bits (RX_END 2+n, RX_ERR 6+n, RX_THR 10+n; the S3's are at 16, 20 and 24).
#[derive(emu_snap::Snap)]
pub struct RmtCompact {
    pub rmt: Rmt,
    ram: RegRam,
}
impl RmtCompact {
    pub fn new(cpu_hz: u64) -> Self {
        RmtCompact {
            rmt: Rmt::new(cpu_hz).with_rx_block(2),
            ram: RegRam::new(),
        }
    }
    fn map(off: u32) -> Option<u32> {
        Some(match off {
            0x00..=0x0c => off,                 // CHnDATA
            0x10 | 0x14 => 0x20 + (off - 0x10), // CH0/1 CONF0 (TX)
            0x18..=0x24 => 0x30 + (off - 0x18), // CH2/3 CONF0, CONF1 (RX)
            0x28 | 0x2c => 0x50 + (off - 0x28), // CH0/1 STATUS
            0x30 | 0x34 => 0x60 + (off - 0x30), // CH2/3 STATUS
            0x50 | 0x54 => 0x90 + (off - 0x50), // CH2/3 RX_CARRIER_RM
            0x60 | 0x64 => 0xb0 + (off - 0x60), // CH2/3 RX_LIM
            0x38 => 0x70,
            0x3c => 0x74,
            0x40 => 0x78,
            0x44 => 0x7c,                       // INT_RAW / ST / ENA / CLR
            0x48 | 0x4c => 0x80 + (off - 0x48), // CH0/1 CARRIER_DUTY
            0x58 | 0x5c => 0xa0 + (off - 0x58), // CH0/1 TX_LIM
            0x68 => 0xc0,
            0x6c => 0xc4,
            0x70 => 0xc8,                           // SYS_CONF, TX_SIM, REF_CNT_RST
            0x400..=0x6fc => 0x800 + (off - 0x400), // symbol memory, 48 words per channel
            _ => return None,
        })
    }
}
/// The receivers' interrupt bits as this map has them, from the shared model's, and back.
fn to_compact(v: u32) -> u32 {
    v & 0x3333 | (v >> 16 & 3) << 2 | (v >> 20 & 3) << 6 | (v >> 24 & 3) << 10
}
fn from_compact(v: u32) -> u32 {
    v & 0x3333 | (v >> 2 & 3) << 16 | (v >> 6 & 3) << 20 | (v >> 10 & 3) << 24
}
/// A receiver's CONF0: MEM_SIZE is 25:23 here (`rmt_reg.h`), 27:24 in the shared model.
fn is_rx_conf0(shared: u32) -> bool { matches!(shared, 0x30 | 0x38) }
fn rx_conf0_to_compact(v: u32) -> u32 { v & !(0x1f << 23) | (v >> 24 & 7) << 23 }
fn rx_conf0_from_compact(v: u32) -> u32 { v & !(0x1f << 23) | (v >> 23 & 7) << 24 }
impl Device for RmtCompact {
    fn read(&mut self, off: u32) -> u32 {
        match Self::map(off) {
            Some(o @ 0x70..=0x78) => to_compact(self.rmt.read(o)),
            Some(0xc4) => { let v = self.rmt.read(0xc4); v & 3 | v >> 2 & 4 }         // TX_SIM_EN is bit 2 here, 4 there
            // a transmitter's STATUS has fields of its own: MEM_RADDR_EX 8:0, STATE 11:9,
            // APB_MEM_WADDR 20:12, MEM_EMPTY 22 (`rmt_reg.h`)
            Some(o @ (0x50 | 0x54)) => { let v = self.rmt.read(o); v & 0x1ff | (v >> 22 & 7) << 9 | (v >> 11 & 0x1ff) << 12 | (v >> 25 & 1) << 22 }
            Some(o) if is_rx_conf0(o) => rx_conf0_to_compact(self.rmt.read(o)),
            Some(o) => self.rmt.read(o),
            None => self.ram.fallback_read(off),
        }
    }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect {
        match Self::map(off) {
            Some(o @ (0x78 | 0x7c)) => self.rmt.write(o, from_compact(v)),
            Some(0xc4) => self.rmt.write(0xc4, v & 3 | (v & 4) << 2),
            Some(o) if is_rx_conf0(o) => self.rmt.write(o, rx_conf0_from_compact(v)),
            Some(o) => self.rmt.write(o, v),
            None => self.ram.fallback_write(off, v),
        }
        WriteEffect::NONE
    }
    fn irq_sources(&self) -> u64 {
        self.rmt.irq() as u64
    }
    fn clock(&self) -> Option<ClockDomain> {
        Some(ClockDomain::Cpu)
    }
    fn tick(&mut self, cycles: u64) {
        self.rmt.tick(cycles)
    }
    fn has_deadline(&self) -> bool {
        true
    }
    fn next_deadline(&self) -> Option<u64> {
        self.rmt.next_deadline()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A receiver with both blocks (MEM_SIZE 2 in CONF0 25:23) keeps 49 codes in order: the 49th
    /// follows the 48th instead of taking the place of the first.
    #[test]
    fn a_receivers_memory_is_as_large_as_its_own_field_says() {
        let mut r = RmtCompact::new(160_000_000);
        assert_eq!(r.read(0x18), 0x30ff_ff02, "reset value");
        r.write(0x18, 2 << 23 | 1000 << 8 | 1);
        r.write(0x1c, 1 << 13 | 1 << 1 | 1);            // MEM_RX_WRAP_EN, MEM_WR_RST, RX_EN
        assert_eq!(r.read(0x18), 2 << 23 | 1000 << 8 | 1);
        let config = r.rmt.rx_config(0);
        let mut events = Vec::new();
        let mut at = 0;
        for n in 0..50 {
            r.rmt.rx[0].edge(true, at, &config, &mut events);
            r.rmt.rx[0].edge(false, at + (n + 1) * config.unit, &config, &mut events);
            at += (n + 101) * config.unit;
        }
        r.rmt.rx_events(0, events);
        let highs = [0, 47, 48].map(|n| r.read(0x400 + 4 * (2 * 48 + n)) & 0x7fff);
        assert_eq!((highs, r.read(0x30) & 0x1ff), ([1, 48, 49], 2 * 48 + 49));

        // the line stays low past the idle threshold: the reception ends, and a pulse after that
        // starts no other one until RX_EN is set anew
        let mut events = Vec::new();
        let pulse = |r: &mut RmtCompact, at: u64, events: &mut Vec<_>| {
            r.rmt.rx[0].edge(true, at, &config, events);
            r.rmt.rx[0].edge(false, at + 7 * config.unit, &config, events);
            r.rmt.rx[0].settle(at + 5000 * config.unit, &config, events);
        };
        pulse(&mut r, at + 5000 * config.unit, &mut events);
        assert_eq!(events.iter().filter(|e| matches!(e, crate::rmt::RxEvent::End)).count(), 1);
        assert_eq!(r.read(0x30) & 0x1ff, 2 * 48 + 50);
        r.write(0x1c, 1 << 13);
        r.write(0x1c, 1 << 13 | 1);
        events.clear();
        pulse(&mut r, at + 20_000 * config.unit, &mut events);
        assert!(events.iter().any(|e| matches!(e, crate::rmt::RxEvent::End)));
    }
}
