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
impl Device for RmtCompact {
    fn read(&mut self, off: u32) -> u32 {
        match Self::map(off) {
            Some(o @ 0x70..=0x78) => to_compact(self.rmt.read(o)),
            Some(0xc4) => { let v = self.rmt.read(0xc4); v & 3 | v >> 2 & 4 }         // TX_SIM_EN is bit 2 here, 4 there
            Some(o) => self.rmt.read(o),
            None => self.ram.fallback_read(off),
        }
    }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect {
        match Self::map(off) {
            Some(o @ (0x78 | 0x7c)) => self.rmt.write(o, from_compact(v)),
            Some(0xc4) => self.rmt.write(0xc4, v & 3 | (v & 4) << 2),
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
    /// A channel mid-transmission raises TX_END/TX_THR from its own symbol clock: while one
    /// runs, time may only be skipped one symbol at a time (the shortest WS2812 symbol is
    /// 0.4 µs; 32 cycles is under that at any RMT divider the led_strip driver uses).
    fn has_deadline(&self) -> bool {
        true
    }
    fn next_deadline(&self) -> Option<u64> {
        Some(if self.rmt.is_running() {
            32
        } else {
            u64::MAX
        })
    }
}
