//! The D-Solution 2.0" 2-mic touch box (Assistant Core 2.0" Touch, OEM SKU ostb-xiaozhi-3st): the
//! 1.83" box's ESP32-S3 N16R8, codecs, amplifier, keys and battery, with a 2.0" 296 × 240 TFT on
//! the NV3030B and a CST816 touch controller on the codecs' I2C bus.
//!
//! The pins are the 1.83" box's (see `box_1_83_2mic`) but for the volume keys, swapped (up on
//! GPIO 40, down on 39), and the CST816 at 0x15, polled (no interrupt line); the 2.0" box has no
//! power latch. From the Assistant Core fork's `main/boards/assistantcore-2.0-touch/config.h` and
//! `assistantcore_board.cc` (the NV3030B driven with the NV3023 driver and the vendor's table;
//! X and Y swapped and both mirrored, gap 24; the CST816 probed at 0x15, its chip ID read at A7h,
//! points read from 02h), and the OEM's pinout (the Vietnam fork's `ostb-xiaozhi-3st/PINOUT.md`:
//! WROOM-1 N16R8, ES8311 + ES7210 + NS4150, NV3030B, CST816S).
//!
//! Guesses (in the README's discrepancies): the glass's mounting is what xiaozhi's swap and
//! mirrors imply; the touch panel is taken to be mounted as the glass is shown (the firmware only
//! counts touches).
use crate::box_1_83_2mic::{assemble, PIN_KEY_39, PIN_KEY_40};
use board_kit::{shared, Board, Device, Family};
use chips::display::nv3030b::NV3030B;
use chips::display::PanelSpec;
use chips::touch::cst816::{self, Cst816, Variant};
use std::sync::OnceLock;

/// The 2.0" glass: the first 296 rows of the NV3030B's 240 × 320 RAM, mounted landscape and half a
/// turn (xiaozhi mirrors both axes as well as swapping them: its gap of 24 counts from the
/// mirrored end); true colours with INVOFF, which the board's table and its `invert_color(false)`
/// leave.
pub const NV3030B_2_0: PanelSpec = PanelSpec { swap_xy: true, upside_down: true, ..NV3030B.glass("NV3030B-296x240", 240, 296, 0, 0) };

/// The family's descriptions, from `device.toml`.
pub fn family() -> &'static Family {
    static FAMILY: OnceLock<Family> = OnceLock::new();
    FAMILY.get_or_init(|| Family::parse(include_str!("device.toml")).unwrap_or_else(|e| panic!("{}/device.toml: {e}", module_path!())))
}

pub fn board() -> Board {
    let touch = shared(Cst816::new(Variant::Cst816s));
    assemble(family().device("assistantcore-2.0-touch"), NV3030B_2_0, PIN_KEY_40, PIN_KEY_39, |b| b.chip(cst816::ADDRESS, &touch))
        .with_touch(&touch, None, 296, 240).ready()
}

pub fn devices() -> Vec<Device> { vec![Device { info: family().device("assistantcore-2.0-touch"), build: Box::new(board) }] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_itself() { board_kit::check_family(family(), &devices()); }
}
