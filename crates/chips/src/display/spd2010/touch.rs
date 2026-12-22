//! The touch part of the SPD2010 display controller (I2C 0x53), as `touch::spd2010`: a small
//! state machine the host walks from the boot code (BIOS) to the CPU to point mode, a status
//! word, and packets of up to ten points.
//!
//! From the reference driver (esp-iot-solution `esp_lcd_touch_spd2010.c`, pinned in the
//! README). Every access starts with a two-byte register address:
//! - 0x20 0x00, read 4: status. Byte 0: bit 0 a point packet, bit 1 a gesture packet, bit 3
//!   aux; byte 1: bit 7 busy, bit 6 in BIOS, bit 5 in CPU, bit 4 TINT low, bit 3 CPU running;
//!   bytes 2-3 the packet length, little-endian (L295-L317);
//! - 0x00 0x03, read the length: the packet, 4 header bytes then 6 per point: ID, X low, Y low,
//!   X high << 4 | Y high, weight; a first ID up to 0x0A marks a point packet, 0xF6 a gesture
//!   (L319-L390). The driver takes a weight of 0 as the finger going up;
//! - 0xFC 0x02, read 8: the packet status, 0x82 = done, 0x00 = more to come with its length in
//!   bytes 2-3 (L392-L407);
//! - 0x26 0x00, read 18: firmware version, PID and the IC name "2010" "SPD" (L428-L455);
//! - commands with two data bytes: 0x02 0x00 0x01 0x00 clears TINT, 0x04 0x00 0x01 0x00 starts
//!   the CPU, 0x50 0x00 0x00 0x00 point mode, 0x46 0x00 0x00 0x00 touch start (L239-L293);
//! - the driver's sequence (L457-L500): in BIOS, clear and start the CPU; in the CPU, point
//!   mode, start, clear; running with an empty packet, clear; with a packet, read it, read the
//!   packet status, clear.
//!
//! Guesses (listed in the display README): after reset the chip is in BIOS with TINT low; the
//! CPU start brings it to the CPU state with TINT low again, and touch start to running; a
//! packet is made per 10 ms scan while touched and once at the lift (weight 0); TINT is low
//! while a packet waits and until the host clears it; all packets are done in one part; the
//! header bytes, the weight of a finger (0x20), the version numbers and the byte order of the
//! IC name; no gesture packets.
use crate::touch::{Fingers, Irq};
use esp_periph::i2c::I2cDevice;

pub const ADDRESS: u8 = 0x53;
const SCAN_NS: u64 = 10_000_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, emu_snap::Snap)]
pub enum State { Bios, Cpu, Running }

#[derive(emu_snap::Snap)]
pub struct Spd2010Touch {
    pub state: State,
    fingers: Fingers<10>,
    packet: Option<Vec<(usize, u16, u16, u8)>>,
    /// the host has read it: a clear of the one before leaves it, and TINT comes back for it
    seen: bool,
    /// TINT, cleared by the host
    tint: bool,
    reg: [u8; 2],
    written: Vec<u8>,
    /// the block as the read under way found it, and the place in it
    block: Vec<u8>,
    pos: usize,
    irq: Irq,
    next_scan: u64,
    pub in_reset: bool,
}

impl Default for Spd2010Touch { fn default() -> Self { Self::new() } }

impl Spd2010Touch {
    pub fn new() -> Self {
        Spd2010Touch { state: State::Bios, fingers: Fingers::default(), packet: None, seen: false, tint: true, reg: [0; 2], written: Vec::new(), block: Vec::new(), pos: 0, irq: Irq::default(), next_scan: 0, in_reset: false }
    }
    fn snapshot(&mut self, lifted: Option<usize>) {
        if self.state != State::Running { return; }
        let mut p: Vec<(usize, u16, u16, u8)> = self.fingers.touches().into_iter().map(|(i, x, y)| (i, x, y, 0x20)).collect();
        if let Some(i) = lifted { let f = self.fingers.f[i]; p.push((i, f.x, f.y, 0)); }
        self.packet = Some(p);
        self.seen = false;
        self.tint = true;
    }
    fn block(&self) -> Vec<u8> {
        match self.reg {
            [0x20, 0x00] => {
                let (exist, len) = match &self.packet { Some(p) if !p.is_empty() => (1u8, 4 + 6 * p.len()), _ => (0, 0) };
                let high = match self.state { State::Bios => 0x40, State::Cpu => 0x20, State::Running => 0x08 } | if self.tint { 0x10 } else { 0 };
                vec![exist, high, len as u8, (len >> 8) as u8]
            }
            [0x00, 0x03] => {
                let mut v = vec![0u8; 4];
                for &(id, x, y, w) in self.packet.iter().flatten() {
                    v.extend_from_slice(&[id as u8, x as u8, y as u8, ((x >> 8) as u8 & 0x0f) << 4 | ((y >> 8) as u8 & 0x0f), w, 0]);
                }
                v
            }
            [0xfc, 0x02] => vec![0, 0, 0, 0, 0, if self.packet.is_some() { 0x82 } else { 0 }, 0, 0],
            [0x26, 0x00] => {
                let mut v = vec![0, 0, 0, 0, 0x01, 0x00, 0x10, 0x20, 0x00, 0x00];
                v.extend_from_slice(b"2010");
                v.extend_from_slice(b"SPD\0");
                v
            }
            _ => Vec::new(),
        }
    }
    fn command(&mut self, w: &[u8]) {
        match w {
            [0x02, 0x00, 0x01, 0x00] => { self.tint = false; if self.seen { self.packet = None; } }
            [0x04, 0x00, 0x01, 0x00] if self.state == State::Bios => { self.state = State::Cpu; self.tint = true; }
            [0x46, 0x00, 0x00, 0x00] if self.state == State::Cpu => self.state = State::Running,
            _ => {}
        }
    }

    pub fn touch(&mut self, id: usize, x: u16, y: u16, down: bool) {
        if self.in_reset || !self.fingers.set(id, x, y, down) || !self.fingers.changed { return; }
        self.fingers.changed = false;
        self.snapshot(if down { None } else { Some(id) });
    }
    pub fn set_reset(&mut self, asserted: bool) {
        if self.in_reset && !asserted { let now = self.irq.now; *self = Spd2010Touch::new(); self.irq.now = now; }
        self.in_reset = asserted;
    }
    pub fn int_low(&self) -> bool { !self.in_reset && self.tint }
    pub fn advance(&mut self, now: u64) {
        self.irq.now = now;
        if now >= self.next_scan {
            self.next_scan = now + SCAN_NS;
            if self.fingers.any() && self.packet.is_none() { self.snapshot(None); }
            if self.packet.is_some() { self.tint = true; }
        }
    }
}

impl I2cDevice for Spd2010Touch {
    fn start(&mut self, read: bool) -> bool {
        if read { self.block = self.block(); if self.reg == [0x00, 0x03] { self.seen = true; } } else { self.written.clear(); }
        self.pos = 0;
        !self.in_reset
    }
    fn write(&mut self, b: u8) -> bool {
        self.written.push(b);
        if self.written.len() == 2 { self.reg = [self.written[0], self.written[1]]; }
        true
    }
    fn read(&mut self) -> u8 { let v = self.block.get(self.pos).copied().unwrap_or(0); self.pos += 1; v }
    fn stop(&mut self) {
        if self.written.len() == 4 { let w = std::mem::take(&mut self.written); self.command(&w); }
        self.written.clear();
    }
}

impl crate::TouchPanel for Spd2010Touch {
    fn touch(&mut self, id: usize, x: u16, y: u16, down: bool) { Spd2010Touch::touch(self, id, x, y, down); }
    fn int_low(&self) -> bool { Spd2010Touch::int_low(self) }
    fn set_reset(&mut self, asserted: bool) { Spd2010Touch::set_reset(self, asserted); }
    fn touches(&self) -> Vec<(usize, u16, u16)> { self.fingers.touches() }
    fn advance(&mut self, now_ns: u64) { Spd2010Touch::advance(self, now_ns); }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::touch::test_bus::{read, write};

    /// tp_read_data L457-L500, step by step; returns the points of a packet
    fn driver_read(t: &mut Spd2010Touch) -> Vec<(u8, u16, u16, u8)> {
        let s = read(t, &[0x20, 0x00], 4).unwrap();
        let (pt, gesture) = (s[0] & 1 != 0, s[0] & 2 != 0);
        let (bios, cpu, run) = (s[1] & 0x40 != 0, s[1] & 0x20 != 0, s[1] & 0x08 != 0);
        let len = u16::from_le_bytes([s[2], s[3]]) as usize;
        let clear = [0x02, 0x00, 0x01, 0x00];
        let mut pts = vec![];
        if bios { write(t, &clear); write(t, &[0x04, 0x00, 0x01, 0x00]); }
        else if cpu { write(t, &[0x50, 0, 0, 0]); write(t, &[0x46, 0, 0, 0]); write(t, &clear); }
        else if run && len == 0 { write(t, &clear); }
        else if pt || gesture {
            let d = read(t, &[0x00, 0x03], len).unwrap();
            if d[4] <= 0x0a && pt {
                assert_eq!((len - 4) % 6, 0);
                for i in 0..(len - 4) / 6 {
                    let o = i * 6;
                    pts.push((d[4 + o], ((d[7 + o] as u16 & 0xf0) << 4) | d[5 + o] as u16, ((d[7 + o] as u16 & 0x0f) << 8) | d[6 + o] as u16, d[8 + o]));
                }
            }
            let h = read(t, &[0xfc, 0x02], 8).unwrap();
            assert_eq!(h[5], 0x82, "one part");
            write(t, &clear);
        }
        pts
    }

    #[test]
    fn esp_iot_solution_sequence_to_points() {
        let mut t = Spd2010Touch::new();
        t.set_reset(true); t.set_reset(false);
        // read_fw_version L428-L455
        let v = read(&mut t, &[0x26, 0x00], 18).unwrap();
        assert_eq!(&v[10..14], b"2010");
        assert!(t.int_low(), "BIOS asks for attention");
        assert_eq!(driver_read(&mut t), vec![]);
        assert_eq!(t.state, State::Cpu);
        assert_eq!(driver_read(&mut t), vec![]);
        assert_eq!(t.state, State::Running);
        assert!(!t.int_low());
        t.touch(0, 0x19b, 0x0c8, true); t.touch(1, 10, 400, true);
        assert!(t.int_low());
        assert_eq!(driver_read(&mut t), vec![(0, 0x19b, 0x0c8, 0x20), (1, 10, 400, 0x20)]);
        assert!(!t.int_low());
        t.advance(10_000_000);
        assert_eq!(driver_read(&mut t).len(), 2, "held fingers, the next scan");
        t.touch(1, 0, 0, false);
        assert_eq!(driver_read(&mut t), vec![(0, 0x19b, 0x0c8, 0x20), (1, 10, 400, 0)], "the lifted finger has weight 0");
        t.touch(0, 0, 0, false);
        driver_read(&mut t);
        assert_eq!(driver_read(&mut t), vec![], "running, empty: cleared");
    }

    /// The finger leaves after the host read the points and before it cleared them.
    #[test]
    fn a_lift_between_a_read_and_its_clear_is_reported() {
        let mut t = Spd2010Touch::new();
        t.set_reset(true); t.set_reset(false);
        for _ in 0..2 { driver_read(&mut t); }
        t.touch(0, 100, 130, true);
        read(&mut t, &[0x00, 0x03], 10).unwrap();
        t.touch(0, 100, 130, false);
        write(&mut t, &[0x02, 0x00, 0x01, 0x00]);
        assert!(!t.int_low(), "the clear releases the line");
        t.advance(10_000_000);
        assert!(t.int_low(), "and it falls again for the lift");
        assert_eq!(driver_read(&mut t), vec![(0, 100, 130, 0)]);
    }
}
