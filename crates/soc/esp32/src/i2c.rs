//! The classic ESP32's I2C controller. The transfer engine is the shared one of `esp-periph`
//! (the later chips' controller); what differs on this chip is wrapped around it here:
//!
//! - the command opcodes are numbered differently (RSTART 0, WRITE 1, READ 2, STOP 3, END 4
//!   instead of RSTART 6, WRITE 1, STOP 2, READ 3, END 4), so command registers are translated
//!   on the way in and out;
//! - a controller paused in an END command holds the clock low, which software reading the
//!   pads can see;
//! - a controller whose outputs reach no pad (another controller was routed to them) loses
//!   arbitration when it tries to start, and sees the bus as busy;
//! - a start whose WRITE commands need more bytes than the transmit FIFO holds waits for them
//!   with the FIFO-empty interrupt raised — the engine runs a command list in one go, while
//!   drivers of the ESP-IDF 3 era start first and fill the FIFO from the interrupt;
//! - SR.ACK_REC is the acknowledge bit as received, where the later chips' RESP_REC is 1 for an ACK.
use esp_periph::device::{Device, WriteEffect};
use esp_periph::i2c::{I2c, INT_END_DETECT};

pub const INT_ARBITRATION_LOST: u32 = 1 << 5;
pub const INT_TXFIFO_EMPTY: u32 = 1 << 1;
pub const INT_TRANS_START: u32 = 1 << 9;
const FIFO_DATA: u32 = 0x1c;
const FIFO_DEPTH: usize = 32;
const OP_WRITE: u32 = 1;
const CTR: u32 = 0x04;
const CTR_TRANS_START: u32 = 1 << 5;
const SR: u32 = 0x08;
const SR_BUS_BUSY: u32 = 1 << 4;
const OPCODE: u32 = 7 << 11;
const OP_RSTART: u32 = 6;
const OP_STOP: u32 = 2;
const OP_END: u32 = 4;

fn is_command(off: u32) -> bool { (0x58..=0x74).contains(&off) }
fn with_opcode(v: u32, f: fn(u32) -> u32) -> u32 { (v & !OPCODE) | (f((v & OPCODE) >> 11) << 11) }
/// Classic numbering to the engine's.
fn to_engine(op: u32) -> u32 { match op { 0 => 6, 2 => 3, 3 => 2, other => other } }
/// And back, for software reading its commands (and their done bits).
fn to_classic(op: u32) -> u32 { match op { 6 => 0, 3 => 2, 2 => 3, other => other } }

#[derive(emu_snap::Snap)]
pub struct I2c32 {
    pub c: I2c,
    /// Paused in an END command: SCL is held low until the next start.
    pub scl_held: bool,
    /// The controller's outputs reach no pad.
    pub detached: bool,
    /// A start (the CTR value written) that waits for transmit data.
    deferred: Option<u32>,
}

impl I2c32 {
    pub fn new() -> Self { I2c32 { c: I2c::new(), scl_held: false, detached: false, deferred: None } }

    /// True when the commands about to run begin a transaction (a start condition comes before
    /// the run ends), as opposed to continuing one after an END.
    fn run_has_start(&mut self) -> bool {
        for n in 0..8 {
            match (self.c.read(0x58 + 4 * n) & OPCODE) >> 11 {
                OP_RSTART => return true,
                OP_STOP | OP_END => return false,
                _ => {}
            }
        }
        false
    }
}
impl I2c32 {
    /// Bytes the WRITE commands of the coming run take from the transmit FIFO.
    fn bytes_needed(&mut self) -> usize {
        let mut n = 0;
        for i in 0..8 {
            let cmd = self.c.read(0x58 + 4 * i);
            match (cmd & OPCODE) >> 11 {
                OP_WRITE => n += (cmd & 0xff) as usize,
                OP_STOP | OP_END => break,
                _ => {}
            }
        }
        n
    }
    fn fifo_len(&mut self) -> usize { ((self.c.read(SR) >> 18) & 0x3f) as usize }
    /// Let the engine run the command list.
    fn run(&mut self, ctr: u32) {
        // the engine runs the commands inside this write: END_DETECT newly raised means it stopped in one
        let pending = self.c.int_raw & INT_END_DETECT;
        self.c.int_raw &= !INT_END_DETECT;
        self.c.write(CTR, ctr);
        self.scl_held = self.c.int_raw & INT_END_DETECT != 0;
        self.c.int_raw |= pending;
    }
}
impl Default for I2c32 { fn default() -> Self { Self::new() } }
impl std::ops::Deref for I2c32 { type Target = I2c; fn deref(&self) -> &I2c { &self.c } }
impl std::ops::DerefMut for I2c32 { fn deref_mut(&mut self) -> &mut I2c { &mut self.c } }

impl Device for I2c32 {
    fn read(&mut self, off: u32) -> u32 {
        match off {
            SR => (self.c.read(off) & !1) | (self.c.acked == Some(false)) as u32 | if self.detached { SR_BUS_BUSY } else { 0 },
            _ if is_command(off) => with_opcode(self.c.read(off), to_classic),
            _ => self.c.read(off),
        }
    }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect {
        match off {
            CTR if v & CTR_TRANS_START != 0 => {
                if self.detached && self.run_has_start() {
                    // the start is not seen on the bus the controller listens to
                    self.c.write(off, v & !CTR_TRANS_START);
                    self.c.int_raw |= INT_ARBITRATION_LOST;
                    return WriteEffect::NONE;
                }
                self.c.int_raw |= INT_TRANS_START;
                let (needed, have) = (self.bytes_needed(), self.fifo_len());
                if have < needed.min(FIFO_DEPTH) {
                    self.c.write(off, v & !CTR_TRANS_START);
                    self.c.int_raw |= INT_TXFIFO_EMPTY;
                    self.deferred = Some(v);
                } else {
                    self.deferred = None;
                    self.run(v);
                }
            }
            FIFO_DATA => {
                self.c.write(off, v);
                if let Some(ctr) = self.deferred {
                    if self.fifo_len() >= self.bytes_needed().min(FIFO_DEPTH) { self.deferred = None; self.run(ctr); }
                }
            }
            _ if is_command(off) => self.c.write(off, with_opcode(v, to_engine)),
            _ => self.c.write(off, v),
        }
        WriteEffect::NONE
    }
    fn irq_sources(&self) -> u64 { self.c.irq() as u64 }
    fn debug(&mut self, on: bool) { self.c.log = on; }
}

#[cfg(test)]
mod tests {
    use super::*;
    use esp_periph::i2c::Reg8Device;

    fn command(op: u32, bytes: u32) -> u32 { (op << 11) | bytes }
    /// Classic opcodes: write the address and a register, END.
    fn address_then_end(c: &mut I2c32, addr: u8) {
        c.write(0x1c, (addr as u32) << 1);
        c.write(0x1c, 0x03);
        c.write(0x58, command(0, 0));
        c.write(0x5c, command(1, 2) | (1 << 8));                 // WRITE 2 bytes, check the acknowledge
        c.write(0x60, command(4, 0));
        c.write(CTR, CTR_TRANS_START);
    }

    #[test]
    fn classic_opcodes_reach_the_engine_and_read_back_unchanged() {
        let mut c = I2c32::new();
        c.attach(0x34, Box::new(Reg8Device::new("pmic", &[(0x03, 0x4a)])));
        address_then_end(&mut c, 0x34);
        assert!(c.scl_held, "paused in END: the clock is held");
        assert_eq!(c.read(0x58) & OPCODE, 0, "RSTART reads back as the classic 0");
        assert_eq!((c.read(0x60) & OPCODE) >> 11, 4);
        assert_eq!(c.read(SR) & 1, 0, "the chip acknowledged");
        // READ one byte, STOP
        c.write(0x1c, (0x34 << 1) | 1);
        c.write(0x58, command(0, 0));
        c.write(0x5c, command(1, 1) | (1 << 8));
        c.write(0x60, command(2, 1) | (1 << 10));
        c.write(0x64, command(3, 0));
        c.write(CTR, CTR_TRANS_START);
        assert!(!c.scl_held);
        assert_eq!(c.read(0x1c), 0x4a);
        address_then_end(&mut c, 0x35);
        assert_eq!(c.read(SR) & 1, 1, "ACK_REC is the bit received: nobody pulled it low");
    }

    #[test]
    fn a_start_before_the_data_waits_for_the_fifo_to_be_filled() {
        let mut c = I2c32::new();
        c.attach(0x34, Box::new(Reg8Device::new("pmic", &[(0x03, 0x03)])));
        c.write(0x58, command(0, 0));
        c.write(0x5c, command(1, 2) | (1 << 8));
        c.write(0x60, command(3, 0));
        c.write(CTR, CTR_TRANS_START);
        assert_ne!(c.read(0x20) & INT_TXFIFO_EMPTY, 0, "the driver is asked for the bytes");
        assert_eq!(c.transactions, 0);
        c.write(FIFO_DATA, 0x34 << 1);
        assert_eq!(c.transactions, 0, "one of two bytes is not enough");
        c.write(FIFO_DATA, 0x03);
        assert_eq!(c.transactions, 1);
        assert_ne!(c.read(0x20) & (1 << 7), 0, "transfer complete");
    }

    #[test]
    fn a_detached_controller_loses_arbitration_and_sees_the_bus_busy() {
        let mut c = I2c32::new();
        c.attach(0x34, Box::new(Reg8Device::new("pmic", &[])));
        c.detached = true;
        assert_ne!(c.read(SR) & SR_BUS_BUSY, 0);
        address_then_end(&mut c, 0x34);
        assert_ne!(c.read(0x20) & INT_ARBITRATION_LOST, 0);
        assert!(!c.scl_held);
        assert_eq!(c.transactions, 0, "nothing reached the chip");
    }
}
