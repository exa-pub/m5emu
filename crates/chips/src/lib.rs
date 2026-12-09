//! The chips on ESP32 development boards, each modelled from its datasheet at the level firmware sees:
//! I2C register files (PMIC, RTC, IMU, touch), the display controller's command set and RAM,
//! an SD card in SPI mode. Nothing here knows which board it is on.
pub mod axp192;
pub mod axp2101;
pub mod bm8563;
pub mod bmi270;
pub mod ft6336u;
pub mod ina3221;
pub mod ip5306;
pub mod panel;
pub mod power;
pub mod mpu6886;
pub mod sdcard;
pub mod sk6812;

use esp_periph::i2c::I2cDevice;
use std::sync::{Arc, Mutex};

/// A chip the board keeps a handle on while the I2C controller owns the bus-side endpoint.
/// `pins` names the (SDA, SCL) GPIOs the chip is wired to, so it answers whichever controller
/// the firmware routes there.
pub struct OnBus<T> { pub chip: Arc<Mutex<T>>, pub pins: Option<(u8, u8)> }
impl<T: I2cDevice> I2cDevice for OnBus<T> {
    fn pins(&self) -> Option<(u8, u8)> { self.pins }
    fn start(&mut self, read: bool) -> bool { self.chip.lock().unwrap().start(read) }
    fn write(&mut self, b: u8) -> bool { self.chip.lock().unwrap().write(b) }
    fn read(&mut self) -> u8 { self.chip.lock().unwrap().read() }
    fn stop(&mut self) { self.chip.lock().unwrap().stop() }
}

/// What a motion sensor is held in: acceleration in g, rotation in degrees per second.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Motion { pub accel_g: [f32; 3], pub gyro_dps: [f32; 3], pub temperature: f32 }
impl Default for Motion { fn default() -> Self { Motion { accel_g: [0.0, 0.0, 1.0], gyro_dps: [0.0; 3], temperature: 28.0 } } }

/// The host-facing side of an accelerometer / gyroscope.
pub trait MotionSensor {
    fn set_motion(&mut self, m: Motion);
    fn motion(&self) -> Motion;
    /// Emulated time, ns, for sensors that keep a sample clock.
    fn advance(&mut self, _now: u64) {}
}
/// The host-facing side of a real-time clock.
pub trait RealTimeClock {
    fn set_unix(&mut self, unix: i64);
    fn unix(&self) -> i64;
    fn advance(&mut self, now: u64);
}
/// The host-facing side of a touch controller.
pub trait TouchPanel {
    /// Finger `id` at panel coordinates.
    fn touch(&mut self, id: usize, x: u16, y: u16, down: bool);
    /// The interrupt line is pulled low.
    fn int_low(&self) -> bool;
    fn set_reset(&mut self, asserted: bool);
    /// Fingers down: (id, x, y).
    fn touches(&self) -> Vec<(usize, u16, u16)>;
}

/// The usual I2C register pointer: the first byte written after a write-addressed start selects
/// the register, further bytes are data; reads continue from the pointer.
#[derive(Default, Clone, Copy)]
pub struct RegPtr { pub ptr: u8, first: bool }
impl RegPtr {
    pub fn start(&mut self, read: bool) { if !read { self.first = true; } }
    /// `Some(reg)` when `b` is data for `reg`, `None` when it was the pointer byte.
    pub fn write(&mut self, b: u8) -> Option<u8> {
        if self.first { self.ptr = b; self.first = false; None } else { Some(self.ptr) }
    }
}

pub(crate) fn bcd(v: u32) -> u8 { (((v / 10) % 10) << 4 | (v % 10)) as u8 }
pub(crate) fn unbcd(v: u8) -> u32 { ((v >> 4) as u32) * 10 + (v & 0x0f) as u32 }
