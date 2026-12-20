//! Stub of the microcontroller on Waveshare's MIPI-DSI display boards (the 10.1-DSI-TOUCH-A among
//! them) at I2C 0x45, the address of the Raspberry Pi touchscreen's ATtiny that these boards follow
//! (Linux `rpi-panel-attiny-regulator.c`, its registers in 0x80..0x9F). The one register firmware
//! is known to use is the backlight's brightness at 0x96, a byte (xiaozhi's
//! `boards/waveshare/esp32-p4-nano`, `CustomBacklight::SetBrightnessImpl`). The part is not
//! named on the boards' pages; every register reads back as written (**guess**), and the
//! brightness is kept for the board to read.
use crate::RegPtr;
use esp_periph::i2c::I2cDevice;

pub const ADDRESS: u8 = 0x45;
pub const REG_BRIGHTNESS: u8 = 0x96;

#[derive(emu_snap::Snap)]
pub struct WaveshareDsiMcu { regs: [u8; 256], p: RegPtr }

impl Default for WaveshareDsiMcu { fn default() -> Self { Self::new() } }
impl WaveshareDsiMcu {
    pub fn new() -> Self { WaveshareDsiMcu { regs: [0; 256], p: RegPtr::default() } }
    /// The backlight's brightness, 0..=255, as the firmware last set it.
    pub fn brightness(&self) -> u8 { self.regs[REG_BRIGHTNESS as usize] }
}

impl I2cDevice for WaveshareDsiMcu {
    fn start(&mut self, read: bool) -> bool { self.p.start(read); true }
    fn write(&mut self, b: u8) -> bool {
        if let Some(r) = self.p.write(b) { self.regs[r as usize] = b; self.p.ptr = r.wrapping_add(1); }
        true
    }
    fn read(&mut self) -> u8 { let v = self.regs[self.p.ptr as usize]; self.p.ptr = self.p.ptr.wrapping_add(1); v }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_brightness_byte_is_kept() {
        let mut m = WaveshareDsiMcu::new();
        // i2c_master_transmit(dev, {0x96, brightness}) as xiaozhi sends it
        assert!(m.start(false) && m.write(REG_BRIGHTNESS) && m.write(180));
        m.stop();
        assert_eq!(m.brightness(), 180);
        assert!(m.start(false) && m.write(REG_BRIGHTNESS));
        assert!(m.start(true));
        assert_eq!(m.read(), 180);
    }
}
