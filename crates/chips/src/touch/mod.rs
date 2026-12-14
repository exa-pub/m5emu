//! Touch controllers. Each chip implements `TouchPanel`, through which the host's pointer
//! becomes fingers on the panel.
pub mod ft6336u;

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
