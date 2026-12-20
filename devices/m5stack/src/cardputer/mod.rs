//! The Cardputer's keyboard, a hook of its wiring (`device.toml`): GPIO8, 9 and 11 drive the
//! 74HC138's A0-A2 (inputs `a0`..`a2`), whose output Yn (active low) is the selected scan line;
//! seven inputs of the SoC (outputs `in0`..`in6`) read the keys on it, pulled low while a held key
//! joins one to the selected line and left floating otherwise. The physical 4 × 14 layout maps
//! onto the 8 × 7 matrix as M5Cardputer's X_map_chart does (xiaozhi `matrix_keyboard.cc` Scan): an
//! even column `c` of row `r` sits on line 4 + (3 - r), input c / 2; an odd column on line 3 - r,
//! input (c - 1) / 2.
use board_kit::data::{Hook, HookDef};
use chips::power::Out;
use std::sync::atomic::{AtomicU8, Ordering};

/// The keys row by row, as the page names them.
pub const KEYS: [[&str; 14]; 4] = [
    ["grave", "1", "2", "3", "4", "5", "6", "7", "8", "9", "0", "minus", "equal", "del"],
    ["tab", "q", "w", "e", "r", "t", "y", "u", "i", "o", "p", "lbracket", "rbracket", "backslash"],
    ["shift", "caps", "a", "s", "d", "f", "g", "h", "j", "k", "l", "semicolon", "quote", "enter"],
    ["ctrl", "opt", "alt", "z", "x", "c", "v", "b", "n", "m", "comma", "dot", "slash", "space"],
];

/// Scan line and input of the key in row `r`, column `c`.
pub fn matrix(r: usize, c: usize) -> (usize, usize) { if c % 2 == 0 { (4 + (3 - r), c / 2) } else { (3 - r, (c - 1) / 2) } }

/// The keys held, bit `line * 7 + input`, and the decoder's address as the SoC drives it (an
/// undriven pin reads low).
#[derive(Default, emu_snap::Snap)]
pub struct Matrix { held: u64, line: AtomicU8 }
const INS: [&str; 7] = ["in0", "in1", "in2", "in3", "in4", "in5", "in6"];
impl Hook for Matrix {
    fn out(&self, name: &str) -> Option<Out> {
        let j = INS.iter().position(|n| *n == name)?;
        let line = self.line.load(Ordering::Relaxed) as u64;
        Some(Out::Level(if self.held >> (line * 7 + j as u64) & 1 != 0 { Some(false) } else { None }))
    }
    fn outs(&self) -> &'static [&'static str] { &INS }
    fn ins(&self) -> &'static [&'static str] { &["a0", "a1", "a2"] }
    fn input(&self, name: &str, asserted: bool) {
        let Some(k) = ["a0", "a1", "a2"].iter().position(|n| *n == name) else { return };
        let bit = 1u8 << k;
        let a = self.line.load(Ordering::Relaxed);
        self.line.store(if asserted { a | bit } else { a & !bit }, Ordering::Relaxed);
    }
    fn key(&mut self, id: &str, down: bool) -> bool {
        for (r, row) in KEYS.iter().enumerate() {
            if let Some(c) = row.iter().position(|k| *k == id) {
                let (line, j) = matrix(r, c);
                let bit = 1u64 << (line * 7 + j);
                if down { self.held |= bit } else { self.held &= !bit }
                return true;
            }
        }
        false
    }
}

/// The hooks the Cardputer's data names.
pub const HOOKS: &[HookDef] = &[("matrix", || Box::new(Matrix::default()))];
