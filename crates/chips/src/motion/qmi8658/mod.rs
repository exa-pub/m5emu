//! QST QMI8658 six-axis IMU (I2C 0x6B or 0x6A), from the register map in SensorLib and the
//! drivers in the README (SensorLib, ESPHome, Waveshare):
//!
//! - WHO_AM_I 00h reads 05h; CTRL1 02h (ADDR_AI b6: the register address advances in a burst;
//!   BE b5), CTRL2 03h accelerometer range 6:4 (±2/4/8/16 g) and ODR 3:0, CTRL3 04h gyroscope
//!   range 6:4 (±16..2048 dps) and ODR, CTRL5 06h filters, CTRL7 08h enables (aEN b0, gEN b1),
//!   CTRL8 09h, CTRL9 0Ah host commands ([SensorQMI8658_Reg.hpp L39-L227]).
//! - STATUSINT 2Dh (Avail b0, CmdDone b7), STATUS0 2Eh (aDA b0, gDA b1), a 24-bit sample
//!   counter 30h..32h, temperature 33h/34h (°C × 256), accelerometer 35h..3Ah and gyroscope
//!   3Bh..40h, 16 bits little end first ([Reg.hpp L285-L342], [ESPHome qmi8658.cpp L86-L116]).
//!   The drivers set BE and still decode little-endian ([Waveshare qmi8658.c L45], [L186-L196]).
//! - Writing B0h to RESET 60h resets the chip; RST_RESULT 4Dh then reads 80h
//!   ([SensorQMI8658.cpp L298-L316]).
//! - A CTRL9 command sets CmdDone; the host acknowledges with command 00h, which clears it
//!   ([SensorQMI8658.cpp L265-L296]). COPY_USID (10h) puts the firmware version at 49h..4Bh and
//!   the unique id at 51h..56h ([L2440-L2476]).
//!
//! Data is the host's `Motion` scaled by the selected ranges. Samples are counted at the output
//! data rate: 7174.4 Hz / 2^n with the gyroscope on, 8000 Hz / 2^n for the accelerometer alone
//! ([Reg.hpp L102-L116], [Waveshare qmi8658.h L68-L80]), 128 / 21 / 11 / 3 Hz in low power.
//!
//! The self-test (datasheet rev A §15) runs when CTRL2.aST or CTRL3.gST (bit 7) is set with the
//! sensors off: STATUSINT.Avail rises after 25 accelerometer samples or 400 ms, clearing the bit
//! clears it, and 51h..56h hold what the electrostatic force moved each axis by, 0.5 mg or
//! 62.5 mdps a step. A working part answers more than 200 mg and 300 dps: 400 mg and 600 dps here
//! (made up). Avail stays up for 1 ms after the bit is cleared (a guess: [SensorLib's gyroscope
//! test][L1944-L1953] ends only if its first read after clearing still sees it).
//!
//! Not modelled: the FIFO (always empty), the motion engine (tap, pedometer, any/no/significant
//! motion), calibration results, the INT pins, the NACK during a reset.
//! Guesses: CTRL1 resets to 20h (BE set, no auto-increment); the data-ready bits clear when the
//! data registers are read; BE does not change the byte order on I2C; REVISION reads 7Ch; the
//! firmware version and unique id bytes are made up.
//!
//! [SensorQMI8658_Reg.hpp L39-L227]: https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/sensor/imu/qmi8658/SensorQMI8658_Reg.hpp#L39-L227
//! [Reg.hpp L285-L342]: https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/sensor/imu/qmi8658/SensorQMI8658_Reg.hpp#L285-L342
//! [Reg.hpp L102-L116]: https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/sensor/imu/qmi8658/SensorQMI8658_Reg.hpp#L102-L116
//! [L1944-L1953]: https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/SensorQMI8658.hpp#L1944-L1953
//! [SensorQMI8658.cpp L298-L316]: https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/sensor/imu/qmi8658/SensorQMI8658.cpp#L298-L316
//! [SensorQMI8658.cpp L265-L296]: https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/sensor/imu/qmi8658/SensorQMI8658.cpp#L265-L296
//! [L2440-L2476]: https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/sensor/imu/qmi8658/SensorQMI8658.cpp#L2440-L2476
//! [ESPHome qmi8658.cpp L86-L116]: https://github.com/esphome/esphome/blob/e7756d910d1228a6e7b5d4227cc49322ab385fee/esphome/components/qmi8658/qmi8658.cpp#L86-L116
//! [Waveshare qmi8658.c L45]: https://github.com/waveshareteam/Waveshare-ESP32-components/blob/c98841fb730c1b9e50f86391d149c872541d0919/sensor/qmi8658/qmi8658.c#L45
//! [L186-L196]: https://github.com/waveshareteam/Waveshare-ESP32-components/blob/c98841fb730c1b9e50f86391d149c872541d0919/sensor/qmi8658/qmi8658.c#L186-L196
//! [Waveshare qmi8658.h L68-L80]: https://github.com/waveshareteam/Waveshare-ESP32-components/blob/c98841fb730c1b9e50f86391d149c872541d0919/sensor/qmi8658/include/qmi8658.h#L68-L80
use crate::{Motion, RegPtr};
use esp_periph::i2c::I2cDevice;

#[derive(emu_snap::Snap)]
pub struct Qmi8658 {
    pub regs: [u8; 128],
    p: RegPtr,
    pub motion: Motion,
    now: u64,
    /// when the sample counter last started (sensors enabled or rate changed), and its value then
    epoch: u64,
    samples_at_epoch: u64,
    /// sample counts the accelerometer / gyroscope data were last read at
    read_at: [u64; 2],
    pub resets: u64,
    /// the self-test: STATUSINT.Avail is up from `.0` until `.1` (ns)
    self_test: Option<(u64, u64)>,
}

impl Default for Qmi8658 { fn default() -> Self { Self::new() } }

impl Qmi8658 {
    pub fn new() -> Self {
        let mut c = Qmi8658 { regs: [0; 128], p: RegPtr::default(), motion: Motion::default(), now: 0, epoch: 0, samples_at_epoch: 0, read_at: [0; 2], resets: 0, self_test: None };
        c.load_defaults();
        c
    }
    fn load_defaults(&mut self) {
        self.regs = [0; 128];
        self.regs[0x00] = 0x05;
        self.regs[0x01] = 0x7c;
        self.regs[0x02] = 0x20;
        self.regs[0x4d] = 0x80;              // RST_RESULT: reset done
        self.samples_at_epoch = 0;
        self.epoch = self.now;
        self.read_at = [0; 2];
        self.self_test = None;
    }
    fn acc_on(&self) -> bool { self.regs[0x08] & 0x01 != 0 }
    fn gyr_on(&self) -> bool { self.regs[0x08] & 0x02 != 0 }
    /// Output data rate, Hz, while something is enabled.
    pub fn odr(&self) -> f64 {
        if !(self.acc_on() || self.gyr_on()) { return 0.0; }
        let code = if self.gyr_on() { self.regs[0x04] & 0x0f } else { self.regs[0x03] & 0x0f };
        match code {
            0x0c => 128.0, 0x0d => 21.0, 0x0e => 11.0, 0x0f => 3.0,
            n => (if self.gyr_on() { 7174.4 } else { 8000.0 }) / f64::from(1u32 << n.min(10)),
        }
    }
    fn samples(&self) -> u64 { self.samples_at_epoch + (self.now.saturating_sub(self.epoch) as f64 * self.odr() / 1e9) as u64 }
    /// Restart the sample clock from now (before a change of rate or enables).
    fn rebase(&mut self) { self.samples_at_epoch = self.samples(); self.epoch = self.now; }
    fn acc_raw(&self, axis: usize) -> i16 {
        if !self.acc_on() { return 0; }
        let range = (2u32 << ((self.regs[0x03] >> 4) & 3)) as f32;
        (self.motion.accel_g[axis] / range * 32768.0).round().clamp(-32768.0, 32767.0) as i16
    }
    fn gyr_raw(&self, axis: usize) -> i16 {
        if !self.gyr_on() { return 0; }
        let range = (16u32 << ((self.regs[0x04] >> 4) & 7)) as f32;
        (self.motion.gyro_dps[axis] / range * 32768.0).round().clamp(-32768.0, 32767.0) as i16
    }
    fn ready(&self) -> [bool; 2] {
        let n = self.samples();
        [self.acc_on() && n > self.read_at[0], self.gyr_on() && n > self.read_at[1]]
    }
    /// CTRL2 or CTRL3 is about to change: its bit 7 starts or ends a self-test of that sensor.
    fn self_test(&mut self, r: u8, v: u8) {
        let (was, now) = (self.regs[r as usize] & 0x80 != 0, v & 0x80 != 0);
        if now && !was && self.regs[0x08] & 3 == 0 {
            let (ns, step) = if r == 0x03 {
                let hz = match v & 0x0f { 0x0c => 128.0, 0x0d => 21.0, 0x0e => 11.0, 0x0f => 3.0, n => 8000.0 / f64::from(1u32 << n) };
                ((25e9 / hz) as u64, 800i16)
            } else { (400_000_000, 9600) };
            self.self_test = Some((self.now + ns, u64::MAX));
            for axis in self.regs[0x51..0x57].chunks_mut(2) { axis.copy_from_slice(&step.to_le_bytes()); }
        } else if was && !now {
            self.self_test = self.self_test.map(|(from, _)| (from, self.now + 1_000_000));
        }
    }
    fn reg(&mut self, r: u8) -> u8 {
        let r = r & 0x7f;
        match r {
            0x2d => { let rd = self.ready(); let test = self.self_test.is_some_and(|(from, to)| (from..to).contains(&self.now)); (self.regs[0x2d] & 0x80) | (rd[0] || rd[1] || test) as u8 }
            0x2e => { let rd = self.ready(); rd[0] as u8 | (rd[1] as u8) << 1 }
            0x30..=0x32 => (self.samples() >> (8 * (r - 0x30))) as u8,
            0x33 | 0x34 => {
                let t = if self.acc_on() || self.gyr_on() { (self.motion.temperature * 256.0).round().clamp(-32768.0, 32767.0) as i16 } else { 0 };
                t.to_le_bytes()[(r - 0x33) as usize]
            }
            0x35..=0x3a => {
                if r == 0x35 { self.read_at[0] = self.samples(); }
                let i = (r - 0x35) as usize; self.acc_raw(i / 2).to_le_bytes()[i % 2]
            }
            0x3b..=0x40 => {
                if r == 0x3b { self.read_at[1] = self.samples(); }
                let i = (r - 0x3b) as usize; self.gyr_raw(i / 2).to_le_bytes()[i % 2]
            }
            0x16 => 0x10,                                       // FIFO_STATUS: empty
            _ => self.regs[r as usize],
        }
    }
    fn command(&mut self, cmd: u8) {
        if cmd == 0x00 { self.regs[0x2d] &= !0x80; return; }      // CTRL_CMD_ACK
        if cmd == 0x10 {
            // COPY_USID: firmware version and unique id (made-up values)
            self.regs[0x49..0x4c].copy_from_slice(&[0x01, 0x00, 0x00]);
            self.regs[0x51..0x57].copy_from_slice(&[0x51, 0x4d, 0x49, 0x86, 0x58, 0x01]);
        }
        self.regs[0x2d] |= 0x80;                                    // CmdDone
    }
    fn set_reg(&mut self, r: u8, v: u8) {
        let r = r & 0x7f;
        match r {
            0x00 | 0x01 | 0x2d..=0x40 => {}                         // identification, status, data: read-only
            0x03 | 0x04 | 0x08 => { if r != 0x08 { self.self_test(r, v); } self.rebase(); self.regs[r as usize] = v; }
            0x0a => { self.regs[0x0a] = v; self.command(v); }
            0x60 => if v == 0xb0 { self.load_defaults(); self.resets += 1; },
            _ => self.regs[r as usize] = v,
        }
    }
    fn auto_increment(&self) -> bool { self.regs[0x02] & 0x40 != 0 }
}

impl I2cDevice for Qmi8658 {
    fn start(&mut self, read: bool) -> bool { self.p.start(read); true }
    fn write(&mut self, b: u8) -> bool {
        if let Some(r) = self.p.write(b) {
            self.set_reg(r, b);
            if self.auto_increment() { self.p.ptr = self.p.ptr.wrapping_add(1); }
        }
        true
    }
    fn read(&mut self) -> u8 {
        let r = self.p.ptr;
        let v = self.reg(r);
        if self.auto_increment() { self.p.ptr = r.wrapping_add(1); }
        v
    }
}

impl crate::MotionSensor for Qmi8658 {
    fn set_motion(&mut self, m: Motion) { self.motion = m; }
    fn motion(&self) -> Motion { self.motion }
    fn advance(&mut self, now: u64) { self.now = now; }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MotionSensor;
    fn wr(c: &mut Qmi8658, r: u8, v: u8) { c.start(false); c.write(r); c.write(v); c.stop(); }
    fn rd(c: &mut Qmi8658, r: u8, n: usize) -> Vec<u8> { c.start(false); c.write(r); c.start(true); let v = (0..n).map(|_| c.read()).collect(); c.stop(); v }
    fn le(b: &[u8], i: usize) -> i16 { i16::from_le_bytes([b[i], b[i + 1]]) }

    #[test]
    fn sensorlib_init_reset_id_and_ctrl9_handshake() {
        let mut c = Qmi8658::new();
        // SensorQMI8658::reset: RESET = B0h, poll RST_RESULT bit 7, then CTRL1 |= ADDR_AI
        wr(&mut c, 0x60, 0xb0);
        assert_eq!(rd(&mut c, 0x4d, 1)[0] & 0x80, 0x80);
        let ctrl1 = rd(&mut c, 0x02, 1)[0];
        wr(&mut c, 0x02, ctrl1 | 0x40);
        assert_eq!(rd(&mut c, 0x00, 1), [0x05], "WHO_AM_I");
        // initImpl: CTRL8 = 80h, writeCommand(COPY_USID): CmdDone appears, ACK clears it
        wr(&mut c, 0x09, 0x80);
        wr(&mut c, 0x0a, 0x10);
        assert_eq!(rd(&mut c, 0x2d, 1)[0] & 0x80, 0x80);
        wr(&mut c, 0x0a, 0x00);
        assert_eq!(rd(&mut c, 0x2d, 1)[0] & 0x80, 0);
        assert_eq!(rd(&mut c, 0x51, 6).len(), 6, "the USID burst");
    }

    /// The procedures of the datasheet §15.1 and §15.2, as SensorLib runs them.
    #[test]
    fn a_self_test_shows_a_working_part() {
        let mut c = Qmi8658::new();
        wr(&mut c, 0x02, 0x60);
        for (ctrl, trigger, ms, limit) in [(0x03, 0x83, 25u64, 400), (0x04, 0x80, 400, 4800)] {
            let start = c.now;
            wr(&mut c, 0x08, 0x00);
            wr(&mut c, ctrl, trigger);
            c.advance(start + (ms - 1) * 1_000_000);
            assert_eq!(rd(&mut c, 0x2d, 1)[0] & 1, 0, "25 samples at 1 kHz, about 400 ms");
            c.advance(start + (ms + 1) * 1_000_000);
            assert_eq!(rd(&mut c, 0x2d, 1)[0] & 1, 1);
            wr(&mut c, ctrl, trigger & 0x7f);
            c.advance(c.now + 20_000_000);
            assert_eq!(rd(&mut c, 0x2d, 1)[0] & 1, 0);
            let v = rd(&mut c, 0x51, 6);
            assert!((0..3).all(|i| le(&v, 2 * i).abs() > limit), "over 200 mg of 0.5 mg, 300 dps of 1/16 dps");
        }
    }

    #[test]
    fn without_auto_increment_a_burst_rereads_one_register() {
        let mut c = Qmi8658::new();
        assert_eq!(rd(&mut c, 0x00, 3), [0x05, 0x05, 0x05]);
        wr(&mut c, 0x02, 0x60);                                         // Waveshare's CTRL1
        assert_eq!(rd(&mut c, 0x00, 2), [0x05, 0x7c]);
    }

    #[test]
    fn esphome_and_waveshare_read_scaled_data() {
        let mut c = Qmi8658::new();
        assert_eq!(rd(&mut c, 0x00, 1), [0x05]);
        wr(&mut c, 0x60, 0xb0);
        wr(&mut c, 0x02, 0x40);                                         // ESPHome's CTRL1
        wr(&mut c, 0x03, (2 << 4) | 0x03);                              // ±8 g, 1 kHz
        wr(&mut c, 0x04, (5 << 4) | 0x03);                              // ±512 dps
        wr(&mut c, 0x06, 0x00);
        wr(&mut c, 0x08, 0x03);
        c.set_motion(Motion { accel_g: [0.5, -1.0, 0.25], gyro_dps: [64.0, 0.0, -512.0], temperature: 25.5 });
        assert_eq!(rd(&mut c, 0x2e, 1)[0] & 0x03, 0, "no sample yet");
        c.advance(2_000_000);
        assert_eq!(rd(&mut c, 0x2e, 1)[0] & 0x03, 0x03, "aDA and gDA");
        // ESPHome update_data: 14 bytes from TEMP_L, °C = raw / 256, LSB = range / 32768
        let b = rd(&mut c, 0x33, 14);
        assert_eq!(le(&b, 0) as f32 / 256.0, 25.5);
        assert_eq!((le(&b, 2), le(&b, 4), le(&b, 6)), (2048, -4096, 1024), "Waveshare: 4096 LSB/g at ±8 g");
        assert_eq!((le(&b, 8), le(&b, 12)), (4096, -32768), "64 LSB/dps at ±512 dps");
        assert_eq!(rd(&mut c, 0x2e, 1)[0] & 0x03, 0, "read: no new sample");
        let ts = rd(&mut c, 0x30, 3);
        assert!(ts[0] > 0, "the sample counter runs");
    }
}
