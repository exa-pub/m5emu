//! Stub of the STM8 on Labplus's Ledong V2, running Labplus's co-processor firmware at I2C 0x11:
//! the model is of what the host sends it, not of the MCU. The one use known is xiaozhi's: a
//! single command byte 04h, written at 400 kHz before the panel is set up, after which the
//! board's LCD has been reset (`labplus_ledong_v2.cc`, `BOARD_STM8_ADDR 17`, `BOARD_STM8_CMD 4`,
//! logged as "Reset LCD."; the panel's own reset pin is not connected to the SoC).
//!
//! Every byte is acknowledged and counted; the last command and the number of 04h commands are
//! kept for the board's wiring. Reads answer 00h. Guesses: that the firmware acknowledges any byte
//! (the README's other functions — motors, the battery level — are reached by commands no
//! published driver shows) and that a read returns zero.
use esp_periph::i2c::I2cDevice;

pub const ADDRESS: u8 = 0x11;
/// The command after which the LCD has been reset.
pub const CMD_LCD_RESET: u8 = 0x04;

#[derive(Default, emu_snap::Snap)]
pub struct Stm8 {
    /// the first byte of the last write transaction
    pub last_command: Option<u8>,
    /// how many LCD resets the host asked for
    pub lcd_resets: u64,
    first: bool,
    pub writes: u64,
}
impl Stm8 {
    pub fn new() -> Self { Self::default() }
}
impl I2cDevice for Stm8 {
    fn start(&mut self, read: bool) -> bool { self.first = !read; true }
    fn write(&mut self, b: u8) -> bool {
        self.writes += 1;
        if self.first {
            self.first = false;
            self.last_command = Some(b);
            if b == CMD_LCD_RESET { self.lcd_resets += 1; }
        }
        true
    }
    fn read(&mut self) -> u8 { 0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xiaozhi_lcd_reset_command() {
        let mut s = Stm8::new();
        assert!(s.start(false));
        assert!(s.write(CMD_LCD_RESET));
        s.stop();
        assert_eq!((s.last_command, s.lcd_resets), (Some(4), 1));
        // a later byte of the same write is not a command
        assert!(s.start(false) && s.write(0x01) && s.write(0x04));
        assert_eq!((s.last_command, s.lcd_resets), (Some(1), 1));
        assert!(s.start(true));
        assert_eq!(s.read(), 0);
    }
}
