//! I2C GPIO expanders. Boards hang resets, enables and interrupt lines on them; each chip
//! implements `IoExpander`, through which a device's wiring reads what it drives and feeds
//! what drives its inputs.
pub mod aw9523b;
pub mod ch32v003;
pub mod ch32v006;
pub mod pca9557;
pub mod m5ioe1;
pub mod pi4ioe5v6408;
pub mod stm32g030;
pub mod stm8;
pub mod t_keyboard;
pub mod tca8418;
pub mod tca9554;
pub mod tca9555;
pub mod xl9535;
pub mod xl9555;

pub trait IoExpander: emu_snap::Snap {
    /// What pin `n` drives: `Some(level)` while it is an output, `None` while it is an input.
    /// An open-drain output driven high is released: `Some(true)` as the pull-up makes it.
    fn output(&self, n: u8) -> Option<bool>;
    /// The level something on the board puts on pin `n`.
    fn set_input(&mut self, n: u8, level: bool);
    /// The expander's interrupt output is asserted (pulled low).
    fn int_low(&self) -> bool;
}
emu_snap::snap_dyn!(dyn IoExpander, dyn IoExpander + Send);
