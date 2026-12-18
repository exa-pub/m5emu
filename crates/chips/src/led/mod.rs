//! Light: addressable LEDs and LED drivers.
pub mod lp5562;
pub mod sk6812;

/// A chip that holds the colours of LEDs it drives itself (a co-processor behind I2C with an LED
/// string on its own pins): the board shows them as a strip.
pub trait LedArray: emu_snap::Snap {
    /// The colours, `[r, g, b]`, in the order of the string.
    fn colors(&self) -> Vec<[u8; 3]>;
}
emu_snap::snap_dyn!(dyn LedArray, dyn LedArray + Send);
