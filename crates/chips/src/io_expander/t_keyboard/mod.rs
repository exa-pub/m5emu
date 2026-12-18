//! LILYGO T-Keyboard: the T-Deck's keyboard, a 5 × 7 key matrix scanned by an ESP32-C3 running
//! LILYGO's `Keyboard_ESP32C3` firmware, an I2C slave at 0x55 to the T-Deck's ESP32-S3. Modelled
//! at the protocol that firmware speaks (`examples/Keyboard_ESP32C3/Keyboard_ESP32C3.ino`, the
//! release flashed as `T-Keyboard_Keyboard_ESP32C3_250620.bin`), not as a C3:
//!
//! - A read returns the last key typed as one character, once, then 00h (`onRequest`); in raw
//!   mode (command 03h, back with 04h) it returns five bytes, one a column, a bit per row held.
//! - A key pressed types `keyboard[col][row]`, or `keyboard_symbol[col][row]` while the sym key
//!   (column 0, row 2) is held, made upper case by subtracting 20h while either shift (1,6),
//!   (2,3) is held (`printMatrix`); Enter (3,3) types 0Dh, Backspace (4,3) 08h, Alt (0,4) with C
//!   types 0Ch, Alt with B toggles the keyboard light and types nothing (`loop`).
//! - Command 01h `duty` sets the keyboard light's PWM duty (0..255), 02h `duty` the duty Alt+B
//!   lights it with when 01h left it at 0.
//!
//! Not modelled: the firmware's I2C update protocol (20h-23h), its scan timing and debounce
//! (keys take effect at once).
use crate::RegPtr;
use esp_periph::i2c::I2cDevice;

pub const ADDRESS: u8 = 0x55;
pub const COLS: usize = 5;
pub const ROWS: usize = 7;

/// `keyboard[col][row]`, 0 where the firmware has NULL.
pub const KEYS: [[u8; ROWS]; COLS] = [
    [b'q', b'w', 0, b'a', 0, b' ', 0],
    [b'e', b's', b'd', b'p', b'x', b'z', 0],
    [b'r', b'g', b't', 0, b'v', b'c', b'f'],
    [b'u', b'h', b'y', 0, b'b', b'n', b'j'],
    [b'o', b'l', b'i', 0, b'$', b'm', b'k'],
];
/// `keyboard_symbol[col][row]`.
pub const SYMBOLS: [[u8; ROWS]; COLS] = [
    [b'#', b'1', 0, b'*', 0, 0, b'0'],
    [b'2', b'4', b'5', b'@', b'8', b'7', 0],
    [b'3', b'/', b'(', 0, b'?', b'9', b'6'],
    [b'_', b':', b')', 0, b'!', b',', b';'],
    [b'+', b'"', b'-', 0, 0, b'.', b'\''],
];
pub const SYM: (usize, usize) = (0, 2);
pub const ALT: (usize, usize) = (0, 4);
pub const LEFT_SHIFT: (usize, usize) = (1, 6);
pub const RIGHT_SHIFT: (usize, usize) = (2, 3);
pub const ENTER: (usize, usize) = (3, 3);
pub const BACKSPACE: (usize, usize) = (4, 3);

#[derive(emu_snap::Snap)]
pub struct TKeyboard {
    held: [[bool; ROWS]; COLS],
    /// the character waiting for the next read
    typed: Option<u8>,
    raw: bool,
    light_on: bool,
    duty: u8,
    alt_b_duty: u8,
    req: Vec<u8>,
    out: Vec<u8>,
    pos: usize,
    p: RegPtr,
}
impl Default for TKeyboard { fn default() -> Self { Self::new() } }

impl TKeyboard {
    pub fn new() -> Self {
        TKeyboard { held: [[false; ROWS]; COLS], typed: None, raw: false, light_on: false, duty: 0, alt_b_duty: 127, req: Vec::new(), out: Vec::new(), pos: 0, p: RegPtr::default() }
    }
    fn active(&self, k: (usize, usize)) -> bool { self.held[k.0][k.1] }
    /// The key at `col`, `row` of the matrix is pressed or released.
    pub fn key(&mut self, col: usize, row: usize, down: bool) {
        if col >= COLS || row >= ROWS || self.held[col][row] == down { return; }
        self.held[col][row] = down;
        if !down { return; }
        let (sym, kb) = (SYMBOLS[col][row], KEYS[col][row]);
        if sym != 0 || kb != 0 {
            let mut c = if self.active(SYM) { sym } else { kb };
            if self.active(LEFT_SHIFT) || self.active(RIGHT_SHIFT) { c = c.wrapping_sub(32); }
            self.typed = Some(c);
        }
        if (col, row) == ENTER { self.typed = Some(0x0d); }
        if (col, row) == BACKSPACE { self.typed = Some(0x08); }
        if self.active(ALT) && (col, row) == (3, 4) {
            self.light_on = !self.light_on;
            self.typed = None;
        }
        if self.active(ALT) && (col, row) == (2, 5) { self.typed = Some(0x0c); }
    }
    /// The keyboard light's duty, 0..1.
    pub fn light(&self) -> f64 {
        if !self.light_on && self.duty == 0 { return 0.0; }
        let d = if self.light_on && self.duty == 0 { self.alt_b_duty } else { self.duty };
        d as f64 / 255.0
    }
    fn command(&mut self) {
        let r = std::mem::take(&mut self.req);
        match r.as_slice() {
            [0x01, duty, ..] => { self.duty = *duty; self.light_on = *duty > 0; }
            [0x02, duty, ..] => { if *duty > 0 { self.alt_b_duty = *duty; } }
            [0x03, ..] => self.raw = true,
            [0x04, ..] => self.raw = false,
            _ => {}
        }
    }
}

impl I2cDevice for TKeyboard {
    fn start(&mut self, read: bool) -> bool {
        self.p.start(read);
        if read {
            self.out = if self.raw {
                (0..COLS).map(|c| (0..ROWS).fold(0u8, |v, r| v | (self.held[c][r] as u8) << r)).collect()
            } else {
                vec![self.typed.take().unwrap_or(0)]
            };
            self.pos = 0;
        } else {
            self.req.clear();
        }
        true
    }
    fn write(&mut self, b: u8) -> bool { self.req.push(b); true }
    fn read(&mut self) -> u8 { let v = self.out.get(self.pos).copied().unwrap_or(0); self.pos += 1; v }
    fn stop(&mut self) { if !self.req.is_empty() { self.command(); } }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read1(k: &mut TKeyboard) -> u8 { k.start(true); let v = k.read(); k.stop(); v }

    /// The T-Deck UnitTest reads one byte at 0x55 and prints what is not 0.
    #[test]
    fn a_key_is_read_once_and_shift_or_sym_change_it() {
        let mut k = TKeyboard::new();
        assert_eq!(read1(&mut k), 0);
        k.key(0, 0, true); k.key(0, 0, false);
        assert_eq!((read1(&mut k), read1(&mut k)), (b'q', 0));
        k.key(1, 6, true); k.key(1, 1, true);
        assert_eq!(read1(&mut k), b'S');
        k.key(1, 6, false); k.key(1, 1, false);
        k.key(0, 2, true); k.key(0, 1, true);
        assert_eq!(read1(&mut k), b'1');
        k.key(0, 2, false); k.key(0, 1, false);
        k.key(3, 3, true);
        assert_eq!(read1(&mut k), 0x0d);
    }

    #[test]
    fn alt_b_and_the_light_commands() {
        let mut k = TKeyboard::new();
        k.key(0, 4, true); k.key(3, 4, true);
        assert!(k.light() > 0.4, "Alt+B lights it at the default duty");
        assert_eq!(read1(&mut k), 0, "and types nothing");
        k.start(false); k.write(0x01); k.write(255); k.stop();
        assert_eq!(k.light(), 1.0);
        k.start(false); k.write(0x03); k.stop();
        k.start(true); let raw: Vec<u8> = (0..5).map(|_| k.read()).collect(); k.stop();
        assert_eq!(raw, vec![1 << 4, 0, 0, 1 << 4, 0]);
    }
}
