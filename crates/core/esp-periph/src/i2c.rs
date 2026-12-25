//! I2C master controller (I2C0/I2C1) and the `I2cDevice` trait the board's bus devices implement.
//! The controller executes the command list (RSTART/WRITE/READ/STOP/END) written by the driver
//! at `trans_start`, moving bytes between the FIFOs and the addressed device, and raises the
//! NACK / END_DETECT / TRANS_COMPLETE interrupts the IDF `i2c_master` driver waits for.
use crate::device::{Device, WriteEffect};
use crate::regram::RegRam;
use std::collections::VecDeque;

pub trait I2cDevice: emu_snap::Snap {
    /// Optional physical (SDA, SCL) attachment. None keeps controller-only addressing.
    fn pins(&self) -> Option<(u8, u8)> { None }
    /// Address phase: the master addressed this device for a read (`read`) or a write. Return ACK.
    fn start(&mut self, _read: bool) -> bool { true }
    /// One data byte from the master. Return ACK.
    fn write(&mut self, b: u8) -> bool;
    /// One data byte to the master.
    fn read(&mut self) -> u8;
    fn stop(&mut self) {}
}
emu_snap::snap_dyn!(dyn I2cDevice, dyn I2cDevice + Send);

pub const INT_END_DETECT: u32 = 1 << 3;
pub const INT_TRANS_COMPLETE: u32 = 1 << 7;
pub const INT_NACK: u32 = 1 << 10;

#[derive(emu_snap::Snap)]
pub struct I2c {
    pub regs: RegRam,
    tx: VecDeque<u8>,
    rx: VecDeque<u8>,
    pub int_raw: u32,
    pub int_ena: u32,
    cmd: [u32; 8],
    devices: Vec<(u8, Box<dyn I2cDevice>)>,
    cur: Option<usize>,
    pins: Option<(u8, u8)>,
    expect_addr: bool,
    /// The acknowledge last received for a byte written: true = ACK, None since a reset. The later
    /// chips' SR.RESP_REC reads 1 after an ACK, though their TRMs say "0: ACK; 1: NACK": esp-hal
    /// takes a completed transfer with the bit clear for a NACK of its last byte, on every chip but
    /// the classic ESP32 (`check_errors`,
    /// <https://github.com/esp-rs/esp-hal/blob/e985953ba69e9c3f10d237aa27df217d6da9bc7b/esp-hal/src/i2c/master/low_level/mod.rs#L1002>),
    /// and works on the chips. After a NACK it is taken to be 0. The classic ESP32's ACK_REC is
    /// the bit as received (TRM register 21.3), 0 after an ACK.
    pub acked: Option<bool>,
    pub log: bool,
    pub transactions: u64,
    /// Bus time (`with_bus_time`): the source clock of SCL in Hz, or 0 for a controller whose
    /// command list completes the moment it starts.
    sclk_hz: u64,
    /// SCL periods the command list now running takes, counted by `run`
    periods: u64,
    /// The command list on the wire, in 16 MHz ticks
    busy: Option<Busy>,
}

/// A command list on the wire: ticks until it completes, and what then becomes visible.
#[derive(emu_snap::Snap)]
struct Busy { left: u64, raise: u32, cmd: [u32; 8], acked: Option<bool> }

/// Ticks per second of the clock a timed controller counts its bus time in (`ClockDomain::Systimer`,
/// 16 MHz on every SoC that has one).
const TIME_BASE_HZ: u64 = 16_000_000;

impl I2c {
    pub fn new() -> Self {
        I2c { regs: RegRam::new(), tx: VecDeque::new(), rx: VecDeque::new(), int_raw: 0, int_ena: 0, cmd: [0; 8], devices: Vec::new(), cur: None, pins: None, expect_addr: false, acked: None,
              log: false, transactions: 0, sclk_hz: 0, periods: 0, busy: None }
    }
    /// A controller whose command list takes the time it takes on the wire: its SCL clock is
    /// `sclk_hz` (the XTAL, 40 MHz, on the S3, C3, C5, C6, P4 and S31) divided by CLK_CONF's
    /// SCLK_DIV_NUM + 1, a period lasts SCL_LOW_PERIOD + 1 + SCL_HIGH_PERIOD + 1 +
    /// SCL_WAIT_HIGH_PERIOD of those clocks (registers 0x00 and 0x38, ESP32-S3 TRM 27.4.7 and
    /// IDF's `i2c_ll_master_cal_bus_clk`), a byte with its acknowledge 9 periods, a start, a
    /// repeated start or a stop one. The bytes move and the devices answer when the list
    /// starts; its interrupts and the done bits of its commands appear when it ends. Ignored:
    /// clock stretching, the setup and hold registers, the glitch filter.
    pub fn with_bus_time(mut self, sclk_hz: u64) -> Self { self.sclk_hz = sclk_hz; self }
    /// Ticks of `TIME_BASE_HZ` the command list just run lasts on the wire.
    fn bus_ticks(&self) -> u64 {
        let div = (self.regs.read(0x54) & 0xff) as u64 + 1;
        let high = self.regs.read(0x38);
        let period = (self.regs.read(0x00) & 0x1ff) as u64 + 1 + (high & 0x1ff) as u64 + 1 + ((high >> 9) & 0x7f) as u64;
        (self.periods * period * div * TIME_BASE_HZ).div_ceil(self.sclk_hz).max(1)
    }
    /// A command list is still on the wire.
    pub fn busy(&self) -> bool { self.busy.is_some() }
    fn complete(&mut self) {
        if let Some(Busy { raise, cmd, acked, .. }) = self.busy.take() {
            self.int_raw |= raise;
            self.acked = acked;
            for (c, done) in self.cmd.iter_mut().zip(cmd) { *c |= done & (1 << 31); }
        }
    }
    /// A device attached at an occupied address and pin pair replaces the one there: a board swapped before
    /// boot (`esp32sim_set_measured_te`) must not leave the old board's devices answering.
    pub fn attach(&mut self, addr: u8, dev: Box<dyn I2cDevice>) {
        match self.devices.iter_mut().find(|(attached, old)| *attached == addr && old.pins() == dev.pins()) {
            Some(slot) => slot.1 = dev,
            None => self.devices.push((addr, dev)),
        }
    }
    pub fn has_pinned_devices(&self) -> bool { self.devices.iter().any(|(_, d)| d.pins().is_some()) }
    /// Current controller route, supplied by the SoC before starting a command list.
    pub fn set_pins(&mut self, pins: Option<(u8, u8)>) {
        if self.pins != pins { self.cur = None; }
        self.pins = pins;
    }
    /// Remove the device at `addr` and return it. If it was selected mid-transfer it gets no
    /// `stop()`; ack-checked writes then NACK and reads return 0xff until the next address phase.
    pub fn detach(&mut self, addr: u8) -> Option<Box<dyn I2cDevice>> {
        let index = self.devices.iter().position(|(attached, _)| *attached == addr)?;
        self.cur = self.cur.and_then(|cur| if cur == index { None } else { Some(cur - usize::from(cur > index)) });
        Some(self.devices.remove(index).1)
    }
    /// Remove every device without resetting registers, FIFOs or interrupt status.
    pub fn clear_devices(&mut self) {
        self.cur = None;
        self.devices.clear();
    }
    pub fn has_device(&self, addr: u8) -> bool { self.devices.iter().any(|(attached, _)| *attached == addr) }
    pub fn irq(&self) -> bool { self.int_raw & self.int_ena != 0 }

    pub fn read(&mut self, off: u32) -> u32 {
        match off {
            0x08 => ((self.acked == Some(true)) as u32) | (self.busy.is_some() as u32) << 4 | ((self.rx.len() as u32 & 0x3f) << 8) | ((self.tx.len() as u32 & 0x3f) << 18),   // SR: resp_rec, bus_busy, rxfifo_cnt, txfifo_cnt
            0x14 => ((self.rx.len() as u32 & 0x1f) << 5) | ((self.tx.len() as u32 & 0x1f) << 15),                        // FIFO_ST: waddr = count, raddr = 0
            0x1c => self.rx.pop_front().unwrap_or(0) as u32,
            0x20 => self.int_raw,
            0x28 => self.int_ena,
            0x2c => self.int_raw & self.int_ena,
            0x58..=0x74 => self.cmd[((off - 0x58) / 4) as usize],
            _ => self.regs.fallback_read(off),
        }
    }

    /// FIFO reset bits are independent and may both be set by one write.
    #[allow(clippy::possible_missing_else)]
    pub fn write(&mut self, off: u32, v: u32) {
        match off {
            0x04 => { self.regs.write(off, v & !(1 << 5)); if v & (1 << 5) != 0 { self.start(); } }             // CTR.TRANS_START
            0x18 => { if v & (1 << 13) != 0 { self.tx.clear(); } if v & (1 << 12) != 0 { self.rx.clear(); } self.regs.write(off, v & !(3 << 12)); }
            0x1c => { if self.tx.len() < 32 { self.tx.push_back(v as u8); } }
            0x24 => self.int_raw &= !v,
            0x28 => self.int_ena = v,
            0x58..=0x74 => self.cmd[((off - 0x58) / 4) as usize] = v & !(1 << 31),
            _ => self.regs.fallback_write(off, v),
        }
    }

    /// TRANS_START: run the command list, at once or (with bus time) completing later.
    fn start(&mut self) {
        if self.sclk_hz == 0 { self.run(); return; }
        // a start while the previous list is on the wire is taken to follow it
        self.complete();
        let (raw, cmd, acked) = (self.int_raw, self.cmd, self.acked);
        self.periods = 0;
        self.run();
        let busy = Busy { left: self.bus_ticks(), raise: self.int_raw & !raw, cmd: self.cmd, acked: self.acked };
        (self.int_raw, self.acked) = (raw, acked);
        for (c, old) in self.cmd.iter_mut().zip(cmd) { *c = (*c & !(1 << 31)) | (old & (1 << 31)); }
        self.busy = Some(busy);
    }

    fn run(&mut self) {
        self.transactions += 1;
        for i in 0..8 {
            let c = self.cmd[i];
            let op = (c >> 11) & 7;
            let n = (c & 0xff) as usize;
            let ack_check = c & (1 << 8) != 0;
            match op {
                6 => { self.expect_addr = true; self.periods += 1; }                     // RSTART
                1 => {                                                                   // WRITE n bytes
                    for _ in 0..n {
                        self.periods += 9;
                        let b = self.tx.pop_front().unwrap_or(0);
                        let ack = if self.expect_addr {
                            self.expect_addr = false;
                            let addr = b >> 1; let rd = b & 1 != 0;
                            self.cur = self.devices.iter().position(|(a, d)| *a == addr && (d.pins().is_none() || d.pins() == self.pins));
                            if self.log { eprintln!("[i2c] start addr {:#04x} {}{} (pins {:?})", addr, if rd { "R" } else { "W" }, if self.cur.is_none() { " (no device)" } else { "" }, self.pins); }
                            let ack = match self.cur { Some(k) => self.devices[k].1.start(rd), None => false };
                            if crate::audit::coverage() { crate::audit::note_i2c(self.pins, addr, ack); }
                            ack
                        } else {
                            if self.log { eprintln!("[i2c]   write {:#04x}", b); }
                            match self.cur { Some(k) => self.devices[k].1.write(b), None => false }
                        };
                        self.acked = Some(ack);
                        if !ack && ack_check {
                            // the master raises NACK_INT and ends the transfer with a STOP, whose
                            // detection raises TRANS_COMPLETE_INT (ESP32-S3 TRM v1.8, 27.4.9
                            // `ack_check_en`, p. 994; 27.7 interrupts, p. 1015). IDF's i2c_master
                            // relies on that second interrupt to finish a read transaction a NACK
                            // cut short (`i2c_isr_receive_handler`, which clears `contains_read`).
                            self.int_raw |= INT_NACK | INT_TRANS_COMPLETE; self.cmd[i] |= 1 << 31;
                            self.periods += 1;
                            if let Some(k) = self.cur.take() { self.devices[k].1.stop(); }
                            return;
                        }
                    }
                }
                3 => {                                                                   // READ n bytes
                    for _ in 0..n {
                        self.periods += 9;
                        let b = match self.cur { Some(k) => self.devices[k].1.read(), None => 0xff };
                        if self.log { eprintln!("[i2c]   read  {:#04x}", b); }
                        if self.rx.len() < 32 { self.rx.push_back(b); }
                    }
                }
                2 => {                                                                   // STOP
                    self.periods += 1;
                    if let Some(k) = self.cur { self.devices[k].1.stop(); }
                    self.cur = None; self.cmd[i] |= 1 << 31; self.int_raw |= INT_TRANS_COMPLETE;
                    return;
                }
                4 => { self.cmd[i] |= 1 << 31; self.int_raw |= INT_END_DETECT; return; } // END: driver continues later
                _ => { self.cmd[i] |= 1 << 31; return; }
            }
            self.cmd[i] |= 1 << 31;
        }
    }
}

impl Default for I2c { fn default() -> Self { Self::new() } }

// ------------------------------------------------------------------ devices

/// Generic 8-bit-register device (audio codecs etc.): first written byte selects the register,
/// following bytes / reads auto-increment.
#[derive(emu_snap::Snap)]
pub struct Reg8Device { pub name: &'static str, pub regs: [u8; 256], ptr: u8, first: bool }
impl Reg8Device {
    pub fn new(name: &'static str, defaults: &[(u8, u8)]) -> Self { let mut d = Reg8Device { name, regs: [0; 256], ptr: 0, first: true }; for &(r, v) in defaults { d.regs[r as usize] = v; } d }
}
impl I2cDevice for Reg8Device {
    fn start(&mut self, read: bool) -> bool { if !read { self.first = true; } true }
    fn write(&mut self, b: u8) -> bool { if self.first { self.ptr = b; self.first = false; } else { self.regs[self.ptr as usize] = b; self.ptr = self.ptr.wrapping_add(1); } true }
    fn read(&mut self) -> u8 { let v = self.regs[self.ptr as usize]; self.ptr = self.ptr.wrapping_add(1); v }
}

impl Device for I2c {
    fn read(&mut self, off: u32) -> u32 { I2c::read(self, off) }
    fn write(&mut self, off: u32, v: u32) -> WriteEffect { I2c::write(self, off, v); WriteEffect::NONE }
    fn irq_sources(&self) -> u64 { self.irq() as u64 }
    fn debug(&mut self, on: bool) { self.log = on; }
    fn clock(&self) -> Option<emu_core::ClockDomain> { (self.sclk_hz != 0).then_some(emu_core::ClockDomain::Systimer) }
    fn tick(&mut self, ticks: u64) {
        if let Some(busy) = &mut self.busy {
            busy.left = busy.left.saturating_sub(ticks);
            if busy.left == 0 { self.complete(); }
        }
    }
    fn has_deadline(&self) -> bool { self.sclk_hz != 0 }
    fn next_deadline(&self) -> Option<u64> { self.busy.as_ref().map(|b| b.left) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[derive(emu_snap::Snap)]
    struct Ack;
    impl I2cDevice for Ack { fn write(&mut self, _: u8) -> bool { true } fn read(&mut self) -> u8 { 0x5a } }
    /// RSTART, WRITE 3 (address and two bytes), STOP at about 100 kHz from the 40 MHz XTAL (the
    /// values IDF writes: SCL_LOW_PERIOD 199, SCL_HIGH_PERIOD 102 with WAIT_HIGH 98, i.e. 401 clocks).
    fn start_write(c: &mut I2c) {
        c.write(0x00, 199);
        c.write(0x38, 98 << 9 | 102);
        c.write(0x28, INT_TRANS_COMPLETE);
        for b in [0x70, 0x80, 0x01] { c.write(0x1c, b); }
        c.write(0x58, 6 << 11);
        c.write(0x5c, 1 << 11 | 1 << 8 | 3);
        c.write(0x60, 2 << 11);
        c.write(0x04, 1 << 5);
    }
    #[test]
    fn a_command_list_completes_after_its_time_on_the_wire() {
        let mut c = I2c::new().with_bus_time(40_000_000);
        c.attach(0x38, Box::new(Ack));
        start_write(&mut c);
        // 1 + 27 + 1 periods of 401 clocks at 40 MHz: 290.7 µs, 4652 ticks of 16 MHz
        assert_eq!(Device::next_deadline(&c), Some(4652));
        assert!(!c.irq() && c.busy() && c.read(0x08) & (1 << 4) != 0, "busy, no interrupt yet");
        assert_eq!(c.read(0x60) >> 31, 0, "the STOP is not done yet");
        Device::tick(&mut c, 4651);
        assert!(!c.irq());
        assert_eq!(c.read(0x08) & 1, 0, "RESP_REC at reset");
        Device::tick(&mut c, 1);
        assert!(c.irq() && !c.busy() && c.read(0x08) & (1 << 4) == 0);
        assert_eq!(c.read(0x60) >> 31, 1, "the STOP is done");
        assert_eq!(c.read(0x08) & 1, 1, "RESP_REC after an acknowledged transfer");
        assert_eq!(Device::next_deadline(&c), None);
    }
    /// esp-hal's `check_errors`: TRANS_COMPLETE with RESP_REC clear is a NACK, also of a byte whose
    /// acknowledge the command list did not check.
    #[test]
    fn resp_rec_tells_the_last_acknowledge() {
        let mut c = I2c::new();
        start_write(&mut c);
        assert_eq!((c.read(0x20) & INT_NACK, c.read(0x08) & 1), (INT_NACK, 0), "nobody at the address");
        c.write(0x18, 1 << 13);                              // the bytes left in the FIFO
        c.attach(0x38, Box::new(Ack));
        start_write(&mut c);
        assert_eq!(c.read(0x08) & 1, 1);
        c.write(0x24, !0);
        c.write(0x18, 1 << 13);
        c.write(0x1c, 0x72);
        c.write(0x5c, 1 << 11 | 1);
        c.write(0x04, 1 << 5);
        assert_eq!((c.read(0x20), c.read(0x08) & 1), (INT_TRANS_COMPLETE, 0));
    }
    #[test]
    fn without_bus_time_it_completes_at_once() {
        let mut c = I2c::new();
        c.attach(0x38, Box::new(Ack));
        start_write(&mut c);
        assert!(c.irq() && !c.busy());
        assert_eq!(Device::clock(&c), None);
    }
}
