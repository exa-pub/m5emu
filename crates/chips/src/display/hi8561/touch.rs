//! The touch half of the Himax HI8561 TDDI (I2C 0x68 on LILYGO's T-Display-P4). The host does
//! not read registers: it reads and writes the touch firmware's memory by 32-bit address.
//!
//! From LILYGO's drivers (cpp_bus_driver at the commit LilygoBox v1.2.4 pins,
//! <https://github.com/Llgok/cpp_bus_driver/blob/d451556effacd85dd59eb82f248e54a5c05c1f39/src/chip/i2c/touch/hi8561_touch.cpp>;
//! SensorLib's <https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/touch/TouchDrvHI8561.hpp>;
//! esp-claw's <https://github.com/espressif/esp-claw/blob/e410e9ebbdbde78e414691907456a61d4b6905f0/application/edge_agent/boards/lilygo/lilygo_t_display_p4_v1/esp_lcd_touch_hi8561.c>):
//! - a backdoor read is the write `F3, address (4 bytes, big-endian), 03` and a repeated-start
//!   read of the bytes from there on; `F2 AA F0 0F 55 68` enters the backdoor mode and
//!   `F2 AA 88 00 00 00` leaves it (cpp_bus_driver d451556 `hi8561_touch.cpp` L708-L746, the
//!   same frame in esp-claw's `esp_lcd_touch_hi8561.c` and SensorLib's `TouchDrvHI8561.hpp`);
//! - a runtime read writes `address (4, big-endian), length (2, big-endian)` and reads that
//!   many bytes; a runtime write appends up to two data bytes (L761-L811);
//! - ERAM is 4 KiB at 0x20011000; it begins with 5Ah A5h (0xA55A little-endian) once the
//!   firmware's section tables are valid, then the number of DSRAM sections (16-bit LE) and
//!   their table, 25 entries of (address, length), 32-bit LE each, at 0x20011004; the number of
//!   ESRAM sections at 0x200110CC and their table at 0x200110D0 (L16-L28, L527-L599);
//! - ESRAM section 1 is the coordinate report, at 0x20011120 (SensorLib `REG_SECTION_INFO`
//!   0x200110D8 must hold `REG_INFO` 0x20011120): the contact count, a sequence number, a
//!   gesture code, ten 5-byte contacts (X and Y big-endian, a pressure byte; FFFF FFFF 00 marks
//!   an edge touch), then five state bytes (L41-L49, L392-L415, `touch_types.h` L15-L17);
//! - DSRAM section 1 is the firmware configuration (X and Y resolution, 16-bit LE, then the X
//!   and Y channel counts), section 3 the host settings (USB state at 32, gesture wake at 34,
//!   high sensitivity at 36, rotation border at 38, virtual proximity at 44, firmware version
//!   at 12, panel information at 56, earphone state at 58), section 4 the debug block
//!   (frequency band at 40) (L25-L39, L601-L706);
//! - TCH_RESET_N resets the touch block, TCH_ATTN (active low) tells the host that coordinates
//!   are ready (HI8561 preliminary datasheet V0.00, section 9.8, p. 115).
//!
//! Guesses (listed in the README): where the DSRAM sections lie and how long the sections are
//! (the driver only checks lower bounds), the number of sections (5 DSRAM, 2 ESRAM), the
//! channel counts, zeros wherever the firmware's own data would be, the ready word valid as
//! soon as reset ends, a report per 10 ms scan while touched and one with no contacts at the
//! lift, contacts packed from slot 0 in finger order with unused slots FFh, a pressure of 40h,
//! no gestures, and a 1 ms low pulse on ATTN per report.
use crate::touch::{Fingers, Irq};
use esp_periph::i2c::I2cDevice;

pub const ADDRESS: u8 = 0x68;
const ERAM: u32 = 0x2001_1000;
const ERAM_SIZE: usize = 4096;
const DSRAM_TABLE: u32 = ERAM + 4;
const ESRAM_COUNT: u32 = DSRAM_TABLE + 25 * 8;
const ESRAM_TABLE: u32 = ESRAM_COUNT + 4;
/// ESRAM section 1: the coordinate report.
pub const REPORT: u32 = 0x2001_1120;
const REPORT_LEN: u32 = 64; // a guess: the driver needs at least 3 + 10 * 5 + 5 = 58
const CONTACTS: usize = 10;
/// The DSRAM sections the drivers use (a guess where they lie): the firmware configuration,
/// the host settings and the debug block, in one span of memory.
const DSRAM: u32 = 0x2000_8000;
const DSRAM_SIZE: usize = 0x300;
const FW_CONFIG: u32 = DSRAM;
const HOST: u32 = DSRAM + 0x100;
const DEBUG: u32 = DSRAM + 0x200;
const SCAN_NS: u64 = 10_000_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, emu_snap::Snap)]
enum Cmd { None, Backdoor, Runtime }

#[derive(emu_snap::Snap)]
pub struct Hi8561Touch {
    width: u16,
    height: u16,
    eram: Vec<u8>,
    dsram: Vec<u8>,
    fingers: Fingers<CONTACTS>,
    /// a report is due at the next scan (a finger moved or lifted)
    pending: bool,
    sequence: u8,
    irq: Irq,
    next_scan: u64,
    /// the bytes of the write phase of the current transaction, and where reads continue
    cmd: Vec<u8>,
    kind: Cmd,
    ptr: u32,
    pub backdoor: bool,
    pub in_reset: bool,
}

impl Hi8561Touch {
    /// The touch half of a panel `width` × `height` pixels, which its firmware reports as its
    /// resolution.
    pub fn new(width: u16, height: u16) -> Self {
        let mut t = Hi8561Touch { width, height, eram: vec![0; ERAM_SIZE], dsram: vec![0; DSRAM_SIZE], fingers: Fingers::default(), pending: false,
            sequence: 0, irq: Irq::default(), next_scan: 0, cmd: Vec::new(), kind: Cmd::None, ptr: 0, backdoor: false, in_reset: false };
        t.boot();
        t
    }
    /// What the touch firmware sets up when it starts: the section tables, its configuration
    /// and an empty report.
    fn boot(&mut self) {
        self.eram.fill(0);
        self.dsram.fill(0);
        self.store(ERAM, &0xA55Au16.to_le_bytes());
        let dsram: [(u32, u32); 5] = [(0, 0), (FW_CONFIG, 8), (0, 0), (HOST, 64), (DEBUG, 64)];
        self.store(ERAM + 2, &(dsram.len() as u16).to_le_bytes());
        for (i, &(a, l)) in dsram.iter().enumerate() { self.section(DSRAM_TABLE + 8 * i as u32, a, l); }
        self.store(ESRAM_COUNT, &2u16.to_le_bytes());
        self.section(ESRAM_TABLE + 8, REPORT, REPORT_LEN);
        let (w, h) = (self.width.to_le_bytes(), self.height.to_le_bytes());
        // the channel counts are a guess
        self.store(FW_CONFIG, &[w[0], w[1], h[0], h[1], 18, 36]);
        self.fingers.clear();
        self.sequence = 0;
        self.pending = false;
        self.backdoor = false;
        self.report();
    }
    fn section(&mut self, entry: u32, addr: u32, len: u32) {
        let mut b = addr.to_le_bytes().to_vec();
        b.extend_from_slice(&len.to_le_bytes());
        self.store(entry, &b);
    }
    fn cell(&mut self, a: u32) -> Option<&mut u8> {
        if (ERAM..ERAM + ERAM_SIZE as u32).contains(&a) { return self.eram.get_mut((a - ERAM) as usize); }
        if (DSRAM..DSRAM + DSRAM_SIZE as u32).contains(&a) { return self.dsram.get_mut((a - DSRAM) as usize); }
        None
    }
    fn store(&mut self, a: u32, bytes: &[u8]) {
        for (i, &b) in bytes.iter().enumerate() { if let Some(c) = self.cell(a.wrapping_add(i as u32)) { *c = b; } }
    }
    /// Memory as the host reads it; zero outside what is modelled.
    pub fn peek(&mut self, a: u32) -> u8 { self.cell(a).map_or(0, |c| *c) }

    /// The coordinate report for the fingers down now.
    fn report(&mut self) {
        let pts = self.fingers.touches();
        let mut r = vec![pts.len() as u8, self.sequence, 0];
        for slot in 0..CONTACTS {
            match pts.get(slot) {
                Some(&(_, x, y)) => { r.extend_from_slice(&x.to_be_bytes()); r.extend_from_slice(&y.to_be_bytes()); r.push(0x40); }
                None => r.extend_from_slice(&[0xff; 5]),
            }
        }
        r.extend_from_slice(&[0; 5]);
        self.store(REPORT, &r);
    }
    fn scan(&mut self) {
        self.sequence = self.sequence.wrapping_add(1);
        self.pending = false;
        self.report();
        self.irq.pulse(1_000_000);
    }

    pub fn touch(&mut self, id: usize, x: u16, y: u16, down: bool) {
        if self.in_reset || !self.fingers.set(id, x, y, down) || !self.fingers.changed { return; }
        self.fingers.changed = false;
        self.pending = true;
    }
    pub fn set_reset(&mut self, asserted: bool) {
        if self.in_reset && !asserted { self.boot(); }
        self.in_reset = asserted;
    }
    pub fn int_low(&self) -> bool { !self.in_reset && self.irq.low() }
    pub fn advance(&mut self, now: u64) {
        self.irq.now = now;
        if now >= self.next_scan {
            self.next_scan = now + SCAN_NS;
            if !self.in_reset && (self.fingers.any() || self.pending) { self.scan(); }
        }
    }
}

impl I2cDevice for Hi8561Touch {
    fn start(&mut self, read: bool) -> bool {
        if self.in_reset { return false; }
        if read {
            // the address of a backdoor read or a runtime read: big-endian after the command byte
            let at = |c: &[u8], i: usize| c.get(i..i + 4).map(|b| u32::from_be_bytes(b.try_into().unwrap()));
            if let Some(a) = match self.kind { Cmd::Backdoor => at(&self.cmd, 1), Cmd::Runtime => at(&self.cmd, 0), Cmd::None => None } { self.ptr = a; }
        } else {
            self.cmd.clear();
            self.kind = Cmd::None;
        }
        true
    }
    fn write(&mut self, b: u8) -> bool {
        if self.cmd.is_empty() { self.kind = match b { 0xf3 | 0xf2 => Cmd::Backdoor, _ => Cmd::Runtime }; }
        self.cmd.push(b);
        true
    }
    fn read(&mut self) -> u8 { let v = self.peek(self.ptr); self.ptr = self.ptr.wrapping_add(1); v }
    fn stop(&mut self) {
        match (self.kind, self.cmd.first()) {
            (Cmd::Backdoor, Some(0xf2)) if self.cmd.len() >= 6 => self.backdoor = self.cmd[2] == 0xf0,
            // a runtime write: address, length, then the data
            (Cmd::Runtime, _) if self.cmd.len() > 6 => {
                let a = u32::from_be_bytes(self.cmd[0..4].try_into().unwrap());
                let n = (u16::from_be_bytes([self.cmd[4], self.cmd[5]]) as usize).min(self.cmd.len() - 6);
                let data = self.cmd[6..6 + n].to_vec();
                self.store(a, &data);
            }
            _ => {}
        }
        self.cmd.clear();
        self.kind = Cmd::None;
    }
}

impl crate::TouchPanel for Hi8561Touch {
    fn touch(&mut self, id: usize, x: u16, y: u16, down: bool) { Hi8561Touch::touch(self, id, x, y, down); }
    fn int_low(&self) -> bool { Hi8561Touch::int_low(self) }
    fn set_reset(&mut self, asserted: bool) { Hi8561Touch::set_reset(self, asserted); }
    fn touches(&self) -> Vec<(usize, u16, u16)> { self.fingers.touches() }
    fn advance(&mut self, now_ns: u64) { Hi8561Touch::advance(self, now_ns); }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::touch::test_bus::{read, write};

    fn mem(t: &mut Hi8561Touch, a: u32, n: usize) -> Vec<u8> {
        let mut cmd = vec![0xf3];
        cmd.extend_from_slice(&a.to_be_bytes());
        cmd.push(0x03);
        read(t, &cmd, n).unwrap()
    }
    fn le32(b: &[u8]) -> u32 { u32::from_le_bytes(b[..4].try_into().unwrap()) }

    /// cpp_bus_driver's `DiscoverRuntimeLayout`: the ready word, the counts, the host and
    /// coordinate sections, which must lie in ERAM and hold the report.
    #[test]
    fn the_section_tables_are_what_lilygo_s_driver_discovers() {
        let mut t = Hi8561Touch::new(540, 1168);
        assert_eq!(mem(&mut t, ERAM, 2), [0x5a, 0xa5]);
        let dsram = u16::from_le_bytes(mem(&mut t, ERAM + 2, 4)[..2].try_into().unwrap()) as u32;
        let esram = u16::from_le_bytes(mem(&mut t, 0x2001_10cc, 4)[..2].try_into().unwrap()) as u32;
        assert!(dsram > 3 && dsram <= 25 && esram > 1 && esram <= 10);
        // SensorLib reads the ESRAM table's second entry at 0x200110D8 and expects 0x20011120
        let coord = mem(&mut t, 0x2001_10d8, 8);
        assert_eq!(le32(&coord), 0x2001_1120);
        assert!(le32(&coord[4..]) >= 58);
        // esp-claw reads 48 bytes from the table's start and takes the address at byte 8
        assert_eq!(le32(&mem(&mut t, 0x2001_10d0, 48)[8..]), 0x2001_1120);
        let host = mem(&mut t, DSRAM_TABLE + 3 * 8, 8);
        assert!(le32(&host) != 0 && le32(&host[4..]) >= 60);
        // the firmware configuration (ReadFirmwareInfoFromSection), inside the backdoor mode
        assert!(write(&mut t, &[0xf2, 0xaa, 0xf0, 0x0f, 0x55, 0x68]) && t.backdoor);
        let cfg = le32(&mem(&mut t, DSRAM_TABLE + 8, 8));
        let c = mem(&mut t, cfg, 6);
        assert_eq!((u16::from_le_bytes([c[0], c[1]]), u16::from_le_bytes([c[2], c[3]])), (540, 1168));
        assert!(c[4] != 0 && c[5] != 0);
        assert!(write(&mut t, &[0xf2, 0xaa, 0x88, 0, 0, 0]) && !t.backdoor);
    }

    #[test]
    fn a_finger_is_reported_at_the_next_scan_and_its_lift_after() {
        let mut t = Hi8561Touch::new(540, 1168);
        assert_eq!(mem(&mut t, REPORT, 3)[0], 0);
        t.advance(0);
        t.touch(0, 300, 1000, true);
        t.advance(SCAN_NS);
        assert!(t.int_low());
        let r = mem(&mut t, REPORT, 58);
        assert_eq!(r[0], 1);
        assert_eq!(&r[3..8], &[0x01, 0x2c, 0x03, 0xe8, 0x40]);
        assert_eq!(&r[8..13], &[0xff; 5], "an unused slot is no edge marker");
        let seq = r[1];
        t.touch(0, 300, 1000, false);
        t.advance(2 * SCAN_NS);
        let r = mem(&mut t, REPORT, 3);
        assert_eq!((r[0], r[1]), (0, seq.wrapping_add(1)));
        t.advance(4 * SCAN_NS);
        assert!(!t.int_low());
        assert_eq!(mem(&mut t, REPORT, 2)[1], seq.wrapping_add(1), "no reports while nothing is touched");
    }

    /// The runtime protocol: SetGestureWakeEnabled writes 01 00 at host + 34; GetFrequencyBand
    /// reads two bytes of the debug block.
    #[test]
    fn runtime_writes_reach_the_host_section() {
        let mut t = Hi8561Touch::new(540, 1168);
        let a = HOST + 34;
        let mut w = a.to_be_bytes().to_vec();
        w.extend_from_slice(&[0, 2, 0x01, 0x00]);
        assert!(write(&mut t, &w));
        let mut r = a.to_be_bytes().to_vec();
        r.extend_from_slice(&[0, 2]);
        assert_eq!(read(&mut t, &r, 2).unwrap(), [0x01, 0x00]);
    }

    #[test]
    fn it_does_not_answer_in_reset_and_starts_over_after() {
        let mut t = Hi8561Touch::new(540, 1168);
        t.touch(0, 10, 10, true);
        t.advance(SCAN_NS);
        t.set_reset(true);
        assert!(!write(&mut t, &[0xf3]));
        t.set_reset(false);
        assert_eq!(mem(&mut t, REPORT, 1)[0], 0);
        assert_eq!(mem(&mut t, ERAM, 2), [0x5a, 0xa5]);
    }
}
