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
//! The FIFO and the self-tests follow the [datasheet] (Rev A, §5.4, §8, §15): FIFO_CTRL 14h (mode
//! 1:0, size 3:2 of 16..128 samples, read mode b7), watermark 13h in samples, the fill level in
//! words of two bytes in 15h and 16h 1:0, with FULL b7, WTM b6, OVFLOW b5 and NOT_EMPTY b4;
//! command 04h empties it, 05h turns to read mode, in which FIFO_DATA 17h hands out the bytes
//! (acceleration before rotation) and nothing is filled in. A self-test starts with b7 of CTRL2
//! or CTRL3 and takes 25 output periods or 400 ms; STATUSINT b0 then stays up until the bit is
//! cleared, and 51h..56h hold the response (U5.11 g, U12.4 dps).
//!
//! Not modelled: the motion engine (tap, pedometer, any/no/significant motion), wake on motion,
//! calibration on demand, the INT pins, the NACK during a reset, the sensors' turn-on times (3 ms
//! and 150 ms, §3.4).
//! Guesses: the data-ready bits clear when the data registers are read, and STATUSINT b0 shows
//! them without the locking mechanism too, where the datasheet has the level of INT2; BE (set at
//! reset) does not change the byte order on I2C, against the datasheet and with every driver
//! checked; the self-tests' responses, the firmware version and the unique id are made up.
//!
//! [datasheet]: https://files.waveshare.com/upload/5/5f/QMI8658A_Datasheet_Rev_A.pdf
//!
//! [SensorQMI8658_Reg.hpp L39-L227]: https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/sensor/imu/qmi8658/SensorQMI8658_Reg.hpp#L39-L227
//! [Reg.hpp L285-L342]: https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/sensor/imu/qmi8658/SensorQMI8658_Reg.hpp#L285-L342
//! [Reg.hpp L102-L116]: https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/sensor/imu/qmi8658/SensorQMI8658_Reg.hpp#L102-L116
//! [SensorQMI8658.cpp L298-L316]: https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/sensor/imu/qmi8658/SensorQMI8658.cpp#L298-L316
//! [SensorQMI8658.cpp L265-L296]: https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/sensor/imu/qmi8658/SensorQMI8658.cpp#L265-L296
//! [L2440-L2476]: https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/sensor/imu/qmi8658/SensorQMI8658.cpp#L2440-L2476
//! [ESPHome qmi8658.cpp L86-L116]: https://github.com/esphome/esphome/blob/e7756d910d1228a6e7b5d4227cc49322ab385fee/esphome/components/qmi8658/qmi8658.cpp#L86-L116
//! [Waveshare qmi8658.c L45]: https://github.com/waveshareteam/Waveshare-ESP32-components/blob/c98841fb730c1b9e50f86391d149c872541d0919/sensor/qmi8658/qmi8658.c#L45
//! [L186-L196]: https://github.com/waveshareteam/Waveshare-ESP32-components/blob/c98841fb730c1b9e50f86391d149c872541d0919/sensor/qmi8658/qmi8658.c#L186-L196
//! [Waveshare qmi8658.h L68-L80]: https://github.com/waveshareteam/Waveshare-ESP32-components/blob/c98841fb730c1b9e50f86391d149c872541d0919/sensor/qmi8658/include/qmi8658.h#L68-L80
use crate::{Motion, RegPtr};
use esp_periph::i2c::I2cDevice;
use std::collections::VecDeque;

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
    /// the FIFO's bytes, the sample count up to which it was filled, and whether data was lost
    fifo: VecDeque<u8>,
    fifo_at: u64,
    fifo_overflow: bool,
    /// a self-test of the accelerometer (0) or gyroscope (1), and when its result is there
    self_test: Option<(usize, u64)>,
    pub resets: u64,
}

impl Default for Qmi8658 { fn default() -> Self { Self::new() } }

impl Qmi8658 {
    pub fn new() -> Self {
        let mut c = Qmi8658 { regs: [0; 128], p: RegPtr::default(), motion: Motion::default(), now: 0, epoch: 0, samples_at_epoch: 0, read_at: [0; 2], fifo: VecDeque::new(), fifo_at: 0, fifo_overflow: false, self_test: None, resets: 0 };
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
        self.fifo_reset();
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
    fn fifo_reset(&mut self) { self.fifo.clear(); self.fifo_at = self.samples(); self.fifo_overflow = false; }
    /// Bytes of one sample: six for each sensor that is on.
    fn sample_bytes(&self) -> usize { 6 * (self.acc_on() as usize + self.gyr_on() as usize) }
    /// Capacity in samples, `None` in bypass mode.
    fn fifo_size(&self) -> Option<usize> { (matches!(self.regs[0x14] & 3, 1 | 2)).then(|| 16 << ((self.regs[0x14] >> 2) & 3)) }
    /// Take the samples since the last time into the FIFO.
    fn fifo_fill(&mut self) {
        let n = self.samples();
        let new = n.saturating_sub(self.fifo_at);
        self.fifo_at = n;
        let (Some(size), bytes) = (self.fifo_size(), self.sample_bytes()) else { return };
        if new == 0 || bytes == 0 || self.regs[0x14] & 0x80 != 0 { return; }
        let mut sample = Vec::with_capacity(bytes);
        if self.acc_on() { for i in 0..3 { sample.extend(self.acc_raw(i).to_le_bytes()); } }
        if self.gyr_on() { for i in 0..3 { sample.extend(self.gyr_raw(i).to_le_bytes()); } }
        let stream = self.regs[0x14] & 3 == 2;
        for _ in 0..new.min(size as u64 + 1) {
            if self.fifo.len() + bytes > size * bytes {
                self.fifo_overflow = true;
                if !stream { break; }
                self.fifo.drain(..bytes.min(self.fifo.len()));
            }
            self.fifo.extend(&sample);
        }
    }
    fn fifo_status(&self) -> u8 {
        let samples = self.fifo.len().checked_div(self.sample_bytes()).unwrap_or(0);
        let full = self.fifo_size().is_some_and(|s| samples >= s);
        let watermark = self.regs[0x13] != 0 && samples >= self.regs[0x13] as usize;
        (full as u8) << 7 | (watermark as u8) << 6 | (self.fifo_overflow as u8) << 5 | (!self.fifo.is_empty() as u8) << 4 | ((self.fifo.len() / 2) >> 8) as u8 & 3
    }
    fn start_self_test(&mut self, sensor: usize) {
        let odr = 7174.4 / f64::from(1u32 << (self.regs[0x03] & 0x0f).min(10));
        let ns = if sensor == 0 { 25.0 / odr * 1e9 } else { 400e6 };
        self.self_test = Some((sensor, self.now + ns as u64));
        // 0.6 g and 500 dps: above the 200 mg and 300 dps a working part gives
        let response = if sensor == 0 { 1229i16 } else { 8000 };
        for i in 0..3 { self.regs[0x51 + 2 * i..0x53 + 2 * i].copy_from_slice(&response.to_le_bytes()); }
    }
    fn reg(&mut self, r: u8) -> u8 {
        let r = r & 0x7f;
        match r {
            0x2d => {
                let avail = match self.self_test {
                    Some((_, at)) => self.now >= at,
                    // the FIFO modes replace data ready; with INT2 selected its watermark shows here
                    None if self.fifo_size().is_some() => self.regs[0x02] & 0x04 == 0 && self.fifo_status() & 0xc0 != 0,
                    None => { let rd = self.ready(); rd[0] || rd[1] }
                };
                (self.regs[0x2d] & 0x80) | avail as u8
            }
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
            0x15 => (self.fifo.len() / 2) as u8,
            0x16 => self.fifo_status(),
            0x17 => if self.regs[0x14] & 0x80 != 0 { self.fifo.pop_front().unwrap_or(0) } else { 0 },
            _ => self.regs[r as usize],
        }
    }
    fn command(&mut self, cmd: u8) {
        if cmd == 0x00 { self.regs[0x2d] &= !0x80; return; }      // CTRL_CMD_ACK
        match cmd {
            0x04 => self.fifo_reset(),
            0x05 => self.regs[0x14] |= 0x80,                        // the FIFO turns to read mode
            _ => {}
        }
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
            0x00 | 0x01 | 0x15..=0x17 | 0x2d..=0x5f => {}           // identification, status, data: read-only
            0x03 | 0x04 | 0x08 => {
                self.rebase();
                let (was, sensor) = (self.regs[r as usize], (r - 0x03) as usize);
                self.regs[r as usize] = v;
                self.fifo_at = self.samples();
                if r != 0x08 && v & !was & 0x80 != 0 && self.regs[0x08] & 3 == 0 { self.start_self_test(sensor); }
                if self.self_test.is_some_and(|(s, _)| self.regs[0x03 + s] & 0x80 == 0) { self.self_test = None; }
            }
            0x14 => {
                self.regs[0x14] = v & 0x8f;
                self.fifo_at = self.samples();
                if v & 3 == 0 { self.fifo_reset(); }
            }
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
            self.fifo_fill();
            self.set_reg(r, b);
            if self.auto_increment() { self.p.ptr = self.p.ptr.wrapping_add(1); }
        }
        true
    }
    fn read(&mut self) -> u8 {
        let r = self.p.ptr;
        self.fifo_fill();
        let v = self.reg(r);
        // a burst from FIFO_DATA drains the FIFO: the address stays
        if self.auto_increment() && r & 0x7f != 0x17 { self.p.ptr = r.wrapping_add(1); }
        v
    }
}

impl crate::MotionSensor for Qmi8658 {
    fn set_motion(&mut self, m: Motion) { self.fifo_fill(); self.motion = m; }
    fn motion(&self) -> Motion { self.motion }
    fn advance(&mut self, now: u64) { self.now = now; self.fifo_fill(); }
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

    #[test]
    fn without_auto_increment_a_burst_rereads_one_register() {
        let mut c = Qmi8658::new();
        assert_eq!(rd(&mut c, 0x00, 3), [0x05, 0x05, 0x05]);
        wr(&mut c, 0x02, 0x60);                                         // Waveshare's CTRL1
        assert_eq!(rd(&mut c, 0x00, 2), [0x05, 0x7c]);
    }

    #[test]
    fn the_fifo_fills_at_the_output_rate_and_drains_through_one_register() {
        // datasheet Rev A §8: a sample is 12 bytes with both sensors on, the level counts words
        let mut c = Qmi8658::new();
        assert_eq!(rd(&mut c, 0x16, 1), [0x00], "NOT_EMPTY is clear");
        wr(&mut c, 0x02, 0x60);
        wr(&mut c, 0x03, 0x15); wr(&mut c, 0x04, 0x55);                 // ±4 g, ±512 dps, 224.2 Hz
        wr(&mut c, 0x13, 4); wr(&mut c, 0x14, 0x01);                    // 16 samples, FIFO mode, watermark 4
        wr(&mut c, 0x08, 0x03);
        c.set_motion(Motion { accel_g: [0.0, 0.0, 1.0], gyro_dps: [64.0, 0.0, 0.0], temperature: 25.0 });
        c.advance(10_000_000);                                          // two samples
        assert_eq!(rd(&mut c, 0x15, 2), [12, 0x10]);
        c.advance(20_000_000);                                          // four
        assert_eq!(rd(&mut c, 0x15, 2), [24, 0x50], "watermark");
        c.advance(1_000_000_000);
        assert_eq!(rd(&mut c, 0x15, 2), [96, 0xf0], "full, and samples were lost");
        wr(&mut c, 0x0a, 0x05);
        let b = rd(&mut c, 0x17, 192);
        for s in b.chunks(12) { assert_eq!((le(s, 4), le(s, 6), le(s, 8)), (8192, 4096, 0)); }
        assert_eq!(rd(&mut c, 0x15, 2), [0, 0x20]);
        wr(&mut c, 0x14, 0x01);
        c.advance(1_010_000_000);
        assert_eq!(rd(&mut c, 0x15, 1), [12], "filling again");
    }

    #[test]
    fn the_self_test_answers_after_25_output_periods() {
        // datasheet Rev A §15.1: above 200 mg on every axis in U5.11, STATUSINT b0 until aST is cleared
        let mut c = Qmi8658::new();
        wr(&mut c, 0x02, 0x60);
        wr(&mut c, 0x03, 0x83);                                         // 896.8 Hz: 28 ms
        c.advance(27_000_000);
        assert_eq!(rd(&mut c, 0x2d, 1)[0] & 1, 0);
        c.advance(29_000_000);
        assert_eq!(rd(&mut c, 0x2d, 1)[0] & 1, 1);
        wr(&mut c, 0x03, 0x03);
        assert_eq!(rd(&mut c, 0x2d, 1)[0] & 1, 0);
        let b = rd(&mut c, 0x51, 6);
        for i in 0..3 { assert!(le(&b, 2 * i).unsigned_abs() as f32 / 2048.0 > 0.2); }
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
