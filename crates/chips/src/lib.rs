//! The chips on ESP32 development boards, each modelled from its datasheet at the level firmware sees:
//! I2C register files (PMIC, RTC, IMU, touch, audio codecs, camera sensors), the display
//! controller's command set and RAM, an SD card in SPI mode. Nothing here knows which board it is on.
//!
//! The chips are grouped by what they do, one directory per chip: `<function>/<chip>/mod.rs`.
//! A function's `mod.rs` holds the host-facing trait its chips implement (`PowerChip`,
//! `MotionSensor`, `RealTimeClock`, `TouchPanel`, `IoExpander`, `EnvironmentSensor`, `LightSensor`,
//! `AudioChip` with `AudioIn` and `AudioOut`, `CameraSensor`), through which the generic board
//! offers web controls for any chip of that kind.
pub mod analog;
pub mod audio;
pub mod camera;
pub mod clock;
pub mod display;
pub mod dsp;
pub mod io_expander;
pub mod led;
pub mod motion;
pub mod power;
pub mod radio;
pub mod rtc;
pub mod sensor;
pub mod storage;
pub mod touch;

pub use camera::{CameraSensor, CameraSource};
pub use motion::{Motion, MotionSensor};
pub use rtc::RealTimeClock;
pub use sensor::{Environment, EnvironmentSensor, Light, LightSensor};
pub use touch::TouchPanel;

use esp_periph::i2c::I2cDevice;
use std::sync::{Arc, Mutex};

/// A chip the board keeps a handle on while the I2C controller owns the bus-side endpoint.
/// `pins` names the (SDA, SCL) GPIOs the chip is wired to, so it answers whichever controller
/// the firmware routes there.
#[derive(emu_snap::Snap)]
pub struct OnBus<T> { pub chip: Arc<Mutex<T>>, pub pins: Option<(u8, u8)> }
impl<T: I2cDevice> I2cDevice for OnBus<T> {
    fn pins(&self) -> Option<(u8, u8)> { self.pins }
    fn start(&mut self, read: bool) -> bool { self.chip.lock().unwrap().start(read) }
    fn write(&mut self, b: u8) -> bool { self.chip.lock().unwrap().write(b) }
    fn read(&mut self) -> u8 { self.chip.lock().unwrap().read() }
    fn stop(&mut self) { self.chip.lock().unwrap().stop() }
}

/// An SPI slave that is not a display or a storage card (a radio, a co-processor): what it
/// shifts out for what it is sent while its select is low. A transaction ends at `deselect`.
pub trait SpiDevice: Send + emu_snap::Snap {
    /// `tx` shifted in; returns the `rx_len` bytes shifted out: in full duplex one for each byte
    /// of `tx` (`rx_len` is `tx.len()`), otherwise the bytes clocked out after `tx`.
    fn transfer(&mut self, tx: &[u8], rx_len: usize, full_duplex: bool) -> Vec<u8>;
    /// The select went high.
    fn deselect(&mut self) {}
    /// The level of its BUSY (or ready, or interrupt) output, where it has one.
    fn busy(&self) -> bool { false }
    /// When (ns) it next does something by itself, where that is known.
    fn next_change(&self) -> Option<u64> { None }
    /// Time passes (`now` in ns).
    fn advance(&mut self, _now: u64) {}
}
emu_snap::snap_dyn!(dyn SpiDevice, dyn SpiDevice + Send);

/// The usual I2C register pointer: the first byte written after a write-addressed start selects
/// the register, further bytes are data; reads continue from the pointer.
#[derive(Default, Clone, Copy, emu_snap::Snap)]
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
