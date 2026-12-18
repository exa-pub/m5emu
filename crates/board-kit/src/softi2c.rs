//! The slave side of an I2C bus whose master toggles SCL and SDA as plain GPIOs. M5GFX probes
//! a board's PMIC this way before it configures any controller, so the chips have to answer
//! edge by edge: start and stop conditions, bits sampled on the rising clock, the slave's
//! acknowledge and read data put on SDA after the falling one.
use esp_periph::i2c::I2cDevice;

#[derive(Default, emu_snap::Snap)]
pub struct SoftI2c {
    /// the lines as the master drives them (true = released)
    pub scl: bool,
    pub sda: bool,
    /// between a start and a stop
    active: bool,
    /// the address byte has been acknowledged
    addressed: bool,
    reading: bool,
    nbits: u8,
    shift: u8,
    out: u8,
    master_nack: bool,
    /// a data byte has gone out and the ninth clock carries the master's acknowledge
    awaiting_ack: bool,
    cur: Option<usize>,
    /// the slave is pulling SDA low
    pub drive_low: bool,
    pub transactions: u64,
}

impl SoftI2c {
    pub fn new() -> Self { SoftI2c { scl: true, sda: true, ..Default::default() } }

    /// The master's lines changed. Returns the slave's new hold on SDA when that changed:
    /// `Some(true)` = pulling low, `Some(false)` = released.
    pub fn lines(&mut self, scl: bool, sda: bool, devices: &mut [(u8, Box<dyn I2cDevice>)]) -> Option<bool> {
        let (was_scl, was_sda) = (self.scl, self.sda);
        self.scl = scl; self.sda = sda;
        let before = self.drive_low;
        if was_scl && scl && was_sda && !sda {
            // start, or a repeated start inside a transaction
            self.active = true; self.addressed = false; self.reading = false; self.nbits = 0; self.shift = 0; self.master_nack = false; self.awaiting_ack = false; self.drive_low = false;
        } else if was_scl && scl && !was_sda && sda {
            // stop
            if let Some(i) = self.cur.take() { devices[i].1.stop(); }
            self.active = false; self.addressed = false; self.drive_low = false;
        } else if self.active && !was_scl && scl {
            // rising clock: a bit is sampled
            if self.nbits < 8 {
                if !(self.reading && self.addressed) { self.shift = (self.shift << 1) | sda as u8; }
                self.nbits += 1;
            } else {
                if std::mem::take(&mut self.awaiting_ack) { self.master_nack = sda; }
                self.nbits = 9;
            }
        } else if self.active && was_scl && !scl {
            // falling clock: the slave may change SDA
            match self.nbits {
                8 if !self.addressed => {
                    let (addr, read) = (self.shift >> 1, self.shift & 1 != 0);
                    self.cur = devices.iter().position(|d| d.0 == addr);
                    if self.cur.is_some_and(|i| devices[i].1.start(read)) {
                        self.addressed = true; self.reading = read; self.master_nack = false; self.drive_low = true; self.transactions += 1;
                    } else {
                        self.cur = None; self.active = false; self.drive_low = false;
                    }
                }
                8 if !self.reading => self.drive_low = self.cur.is_some_and(|i| devices[i].1.write(self.shift)),
                8 => { self.drive_low = false; self.awaiting_ack = true; }      // the master's turn to acknowledge
                9 => {
                    self.nbits = 0; self.shift = 0;
                    if self.reading && self.addressed && !self.master_nack {
                        self.out = self.cur.map_or(0xff, |i| devices[i].1.read());
                        self.drive_low = self.out & 0x80 == 0;
                    } else {
                        self.drive_low = false;
                    }
                }
                n if self.reading && self.addressed && !self.master_nack => self.drive_low = self.out & (0x80 >> n) == 0,
                _ => {}
            }
        }
        (self.drive_low != before).then_some(self.drive_low)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use esp_periph::i2c::Reg8Device;

    struct Master<'a> { bus: SoftI2c, devices: &'a mut [(u8, Box<dyn I2cDevice>)], scl: bool, sda: bool, slave_low: bool }
    impl Master<'_> {
        fn set(&mut self, scl: bool, sda: bool) {
            self.scl = scl; self.sda = sda;
            if let Some(low) = self.bus.lines(scl, sda, self.devices) { self.slave_low = low; }
        }
        fn start(&mut self) { self.set(self.scl, true); self.set(true, true); self.set(true, false); self.set(false, false); }
        fn stop(&mut self) { self.set(false, false); self.set(true, false); self.set(true, true); }
        /// Clock one bit out; returns the level of the line at the rising edge.
        fn bit(&mut self, sda: bool) -> bool { self.set(false, sda); self.set(true, sda); let level = sda && !self.slave_low; self.set(false, sda); level }
        /// Send a byte; true when the slave acknowledged.
        fn write(&mut self, b: u8) -> bool { for i in 0..8 { self.bit(b & (0x80 >> i) != 0); } !self.bit(true) }
        fn read(&mut self, ack: bool) -> u8 { let mut v = 0; for _ in 0..8 { v = (v << 1) | self.bit(true) as u8; } self.bit(!ack); v }
    }

    #[test]
    fn a_register_is_written_and_read_back_bit_by_bit() {
        let mut devices: Vec<(u8, Box<dyn I2cDevice>)> = vec![(0x34, Box::new(Reg8Device::new("pmic", &[(0x03, 0x03), (0x04, 0xa5)])))];
        let mut m = Master { bus: SoftI2c::new(), devices: &mut devices, scl: true, sda: true, slave_low: false };
        m.start();
        assert!(!m.write(0x10 << 1), "nobody at 0x10");
        m.stop();
        m.start();
        assert!(m.write(0x34 << 1) && m.write(0x03));
        m.start();                                          // repeated start
        assert!(m.write((0x34 << 1) | 1));
        assert_eq!((m.read(true), m.read(false)), (0x03, 0xa5));
        m.stop();
        assert!(!m.slave_low, "bus released after the stop");
        m.start();
        assert!(m.write(0x34 << 1) && m.write(0x04) && m.write(0x5a));
        m.stop();
        m.start(); m.write(0x34 << 1); m.write(0x04); m.start(); m.write((0x34 << 1) | 1);
        assert_eq!(m.read(false), 0x5a);
        m.stop();
        assert_eq!(m.bus.transactions, 5);
    }
}
