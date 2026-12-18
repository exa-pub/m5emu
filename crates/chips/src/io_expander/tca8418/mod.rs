//! TI TCA8418: an I2C keypad scan controller (0x34) for up to 8 rows × 10 columns, whose pins
//! not in the matrix are GPIOs. Modelled from the register map and the behaviour its drivers
//! rely on (TI datasheet SCPS215, section 8.6; Adafruit_TCA8418 `Adafruit_TCA8418_registers.h`;
//! xiaozhi `m5stack/cardputer-adv/tca8418_keyboard.cc`):
//!
//! - CFG 01h (bit 7 AI auto-increment, bit 5 OVR_FLOW_M, bit 4 INT_CFG, bit 0 KE_IEN), INT_STAT
//!   02h (bit 0 K_INT, bit 3 OVR_FLOW; a 1 written clears), KEY_LCK_EC 03h (bits 3:0 the number of
//!   events in the FIFO), KEY_EVENT_A..J 04h-0Dh (reading A pops the oldest event: bit 7 set for a
//!   press, bits 6:0 the key number `row × 10 + column + 1`; 00h when empty), KP_GPIO1-3
//!   1Dh-1Fh (1 = the pin is a row R0-R7 / column C0-C9 of the matrix), and the GPIO registers
//!   kept as written.
//! - A key of the matrix (its row and column both enabled in KP_GPIO) that is pressed or
//!   released queues an event in the ten-deep FIFO and sets K_INT. When the FIFO is full, a new
//!   event is lost and OVR_FLOW set, or with OVR_FLOW_M the oldest is dropped for it.
//! - INT (open drain) is low while K_INT is set and KE_IEN enabled, or OVR_FLOW is set.
//! - Without AI the register pointer stays where it is: KEY_EVENT_A read again pops the next
//!   event, which is how the drivers drain the FIFO in one read transaction.
//!
//! - K_INT cannot be cleared while events are queued, which M5Cardputer's reader relies on to
//!   read one event per pass (`TCA8418.cpp`, update()).
//!
//! Guesses: K_INT stays set after the read that empties the FIFO, until it is cleared; INT_CFG's 50 µs deassertion pulse is not modelled (the level is what
//! the drivers wait on); no debounce time (events are queued at once); keypad lock, GPI events
//! and the CTRL-ALT-DEL detection are not modelled.
use crate::RegPtr;
use esp_periph::i2c::I2cDevice;
use std::collections::VecDeque;

pub const ADDRESS: u8 = 0x34;
pub const FIFO_DEPTH: usize = 10;

#[derive(emu_snap::Snap)]
pub struct Tca8418 {
    pub regs: [u8; 0x30],
    fifo: VecDeque<u8>,
    /// keys held, by key number - 1
    held: [bool; 80],
    p: RegPtr,
}
impl Default for Tca8418 { fn default() -> Self { Self::new() } }

impl Tca8418 {
    pub fn new() -> Self { Tca8418 { regs: [0; 0x30], fifo: VecDeque::new(), held: [false; 80], p: RegPtr::default() } }
    fn in_matrix(&self, row: u8, col: u8) -> bool {
        let rows = self.regs[0x1d];
        let cols = self.regs[0x1e] as u16 | (self.regs[0x1f] as u16 & 3) << 8;
        row < 8 && col < 10 && rows & (1 << row) != 0 && cols & (1 << col) != 0
    }
    /// The key at `row`, `col` is pressed or released.
    pub fn key(&mut self, row: u8, col: u8, down: bool) {
        if row >= 8 || col >= 10 { return; }
        let n = row * 10 + col;
        if self.held[n as usize] == down { return; }
        self.held[n as usize] = down;
        if !self.in_matrix(row, col) { return; }
        let event = (down as u8) << 7 | (n + 1);
        if self.fifo.len() >= FIFO_DEPTH {
            self.regs[0x02] |= 0x08;
            if self.regs[0x01] & 0x20 == 0 { return; }
            self.fifo.pop_front();
        }
        self.fifo.push_back(event);
        self.regs[0x02] |= 0x01;
    }
    pub fn int_low(&self) -> bool { (self.regs[0x02] & 0x01 != 0 && self.regs[0x01] & 0x01 != 0) || self.regs[0x02] & 0x08 != 0 }
    pub fn events(&self) -> usize { self.fifo.len() }
    fn read_reg(&mut self, r: u8) -> u8 {
        match r {
            0x03 => (self.regs[0x03] & 0xf0) | self.fifo.len() as u8,
            0x04 => self.fifo.pop_front().unwrap_or(0),
            0x05..=0x0d => self.fifo.get((r - 0x04) as usize).copied().unwrap_or(0),
            _ => self.regs.get(r as usize).copied().unwrap_or(0),
        }
    }
    fn write_reg(&mut self, r: u8, v: u8) {
        match r {
            // K_INT stays set while events are queued (M5Cardputer `TCA8418.cpp` update(): "if
            // there are pending events it is not cleared")
            0x02 => { self.regs[0x02] &= !(v & 0x1f); if !self.fifo.is_empty() { self.regs[0x02] |= 0x01; } }
            0x03..=0x0d => {}
            _ => if let Some(slot) = self.regs.get_mut(r as usize) { *slot = v; },
        }
    }
    fn advance_ptr(&mut self) { if self.regs[0x01] & 0x80 != 0 { self.p.ptr = self.p.ptr.wrapping_add(1); } }
}

impl I2cDevice for Tca8418 {
    fn start(&mut self, read: bool) -> bool { self.p.start(read); true }
    fn write(&mut self, b: u8) -> bool {
        if let Some(r) = self.p.write(b) { self.write_reg(r, b); self.advance_ptr(); }
        true
    }
    fn read(&mut self) -> u8 { let v = self.read_reg(self.p.ptr); self.advance_ptr(); v }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wr(c: &mut Tca8418, r: u8, v: u8) { c.start(false); c.write(r); c.write(v); c.stop(); }
    fn rd(c: &mut Tca8418, r: u8) -> u8 { c.start(false); c.write(r); c.start(true); let v = c.read(); c.stop(); v }

    /// xiaozhi's Tca8418Keyboard: ConfigureMatrix, FlushEvents, EnableInterrupts, then the task
    /// that drains INT_STAT / KEY_EVENT_A after each interrupt.
    #[test]
    fn xiaozhi_reads_a_key_press_and_release() {
        let mut c = Tca8418::new();
        wr(&mut c, 0x1d, 0x7f); wr(&mut c, 0x1e, 0xff); wr(&mut c, 0x1f, 0x00);
        assert_eq!(rd(&mut c, 0x04), 0, "nothing queued");
        wr(&mut c, 0x02, 0x1f);
        wr(&mut c, 0x01, 0x01 | 0x20 | 0x10);
        assert!(!c.int_low());
        c.key(2, 5, true);
        c.key(2, 5, false);
        assert!(c.int_low());
        assert_eq!(rd(&mut c, 0x03) & 0x0f, 2);
        assert_eq!(rd(&mut c, 0x02) & 0x01, 1);
        assert_eq!(rd(&mut c, 0x04), 0x80 | 26, "row 2 col 5 pressed: 2 * 10 + 5 + 1");
        assert_eq!(rd(&mut c, 0x04), 26, "released");
        assert_eq!(rd(&mut c, 0x04), 0);
        wr(&mut c, 0x02, 0x1f);
        assert!(!c.int_low());
    }

    /// M5Cardputer's TCA8418KeyboardReader::update(): one event a pass, then INT_STAT written 1
    /// and read back; K_INT stays while events are left.
    #[test]
    fn m5cardputer_reads_one_event_a_pass() {
        let mut c = Tca8418::new();
        wr(&mut c, 0x1d, 0x7f); wr(&mut c, 0x1e, 0xff); wr(&mut c, 0x01, 0x03);
        c.key(0, 4, true); c.key(0, 4, false);
        assert_eq!(rd(&mut c, 0x04), 0x85);
        wr(&mut c, 0x02, 1);
        assert_eq!(rd(&mut c, 0x02) & 1, 1, "one event left");
        assert_eq!(rd(&mut c, 0x04), 0x05);
        wr(&mut c, 0x02, 1);
        assert_eq!(rd(&mut c, 0x02) & 1, 0);
        assert!(!c.int_low());
    }

    #[test]
    fn keys_outside_the_matrix_queue_nothing_and_a_full_fifo_overflows() {
        let mut c = Tca8418::new();
        wr(&mut c, 0x1d, 0x01); wr(&mut c, 0x1e, 0x01); wr(&mut c, 0x01, 0x01);
        c.key(1, 0, true);
        assert_eq!(c.events(), 0);
        for _ in 0..6 { c.key(0, 0, true); c.key(0, 0, false); }
        assert_eq!(c.events(), FIFO_DEPTH);
        assert_eq!(rd(&mut c, 0x02) & 0x08, 0x08, "overflow");
        assert_eq!(rd(&mut c, 0x04), 0x81, "the first events kept without OVR_FLOW_M");
    }

    #[test]
    fn auto_increment_reads_the_registers_in_turn() {
        let mut c = Tca8418::new();
        wr(&mut c, 0x01, 0x80);
        c.start(false); c.write(0x1d); c.write(0x12); c.write(0x34); c.stop();
        assert_eq!((rd(&mut c, 0x1d), rd(&mut c, 0x1e)), (0x12, 0x34));
    }
}
