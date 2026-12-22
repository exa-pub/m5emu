//! Touch controllers. Each chip implements `TouchPanel`, through which the host's pointer
//! becomes fingers on the panel.
//!
//! What the chips here share: fingers the host puts down and lifts (`Finger`), an interrupt
//! line that some chips pulse and others hold (`Irq`), the board time a chip is told about
//! (`TouchPanel::advance`), and the stroke a finger draws, from which the chips that report
//! gestures derive them (`Stroke`).
/// The touch part of the AXS15231B display controller (the chip's directory is the display's).
#[path = "../display/axs15231b/touch.rs"]
pub mod axs15231b;
pub mod chsc5816;
pub mod cst816;
pub mod cst820;
pub mod cst226se;
pub mod cst3530;
pub mod cst9217;
pub mod cst9220;
pub mod ft3168;
pub mod ft5x06;
pub mod ft6146;
pub mod ft6336u;
pub mod gt1151;
pub mod gt911;
pub mod gt9895;
/// The touch half of the HI8561 TDDI (the chip's directory is the display's).
#[path = "../display/hi8561/touch.rs"]
pub mod hi8561;
pub mod mpr121;
pub mod si12t;
/// The touch part of the SPD2010 display controller (the chip's directory is the display's).
#[path = "../display/spd2010/touch.rs"]
pub mod spd2010;
/// The touch half of the ST7123 TDDI (the chip's directory is the display's).
#[path = "../display/st7123/touch.rs"]
pub mod st7123;
#[path = "../display/st77922/touch.rs"]
pub mod st77922;
pub mod tt21100;
pub mod xpt2046;

/// The host-facing side of a touch controller.
pub trait TouchPanel: emu_snap::Snap {
    /// Finger `id` at panel coordinates.
    fn touch(&mut self, id: usize, x: u16, y: u16, down: bool);
    /// The interrupt line is pulled low.
    fn int_low(&self) -> bool;
    fn set_reset(&mut self, asserted: bool);
    /// Fingers down: (id, x, y).
    fn touches(&self) -> Vec<(usize, u16, u16)>;
    /// Board time in ns, for chips that scan, pulse their interrupt or fall asleep on their own.
    fn advance(&mut self, _now_ns: u64) {}
    /// The level the host drives the interrupt line to, `None` while it does not drive it. Told
    /// before every change of the reset line, for chips that latch a strap from it when reset
    /// ends (the Goodix address).
    fn int_driven(&mut self, _level: Option<bool>) {}
    /// Touch key `n` of the controller (a marked area beside the display it reports as a key
    /// rather than as a point) pressed or released; false when the chip has no such key.
    fn key(&mut self, _n: usize, _down: bool) -> bool { false }
}
emu_snap::snap_dyn!(dyn TouchPanel, dyn TouchPanel + Send);

/// A finger as the host put it on the glass.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, emu_snap::Snap)]
pub struct Finger { pub down: bool, pub x: u16, pub y: u16 }

/// Up to `N` fingers by id, with the ids that changed since the chip last reported.
#[derive(Clone, Copy, Debug, emu_snap::Snap)]
pub struct Fingers<const N: usize> { pub f: [Finger; N], pub changed: bool }
impl<const N: usize> Default for Fingers<N> { fn default() -> Self { Fingers { f: [Finger::default(); N], changed: false } } }
impl<const N: usize> Fingers<N> {
    /// Returns whether finger `id` exists on this chip.
    pub fn set(&mut self, id: usize, x: u16, y: u16, down: bool) -> bool {
        let Some(f) = self.f.get_mut(id) else { return false };
        let new = if down { Finger { down, x, y } } else { Finger { down: false, ..*f } };
        if new != *f { *f = new; self.changed = true; }
        true
    }
    pub fn count(&self) -> usize { self.f.iter().filter(|f| f.down).count() }
    pub fn any(&self) -> bool { self.f.iter().any(|f| f.down) }
    /// Fingers down, in id order: (id, finger).
    pub fn down(&self) -> impl Iterator<Item = (usize, Finger)> + '_ { self.f.iter().copied().enumerate().filter(|(_, f)| f.down) }
    pub fn touches(&self) -> Vec<(usize, u16, u16)> { self.down().map(|(i, f)| (i, f.x, f.y)).collect() }
    pub fn clear(&mut self) { *self = Self::default(); }
}

/// An interrupt output: low while a level is held (`hold`) or a pulse lasts. What a chip has to
/// say while its line is still low for the last thing gets a pulse of its own after it: the
/// host acts on the edge, and may have read the chip before the second thing happened.
#[derive(Clone, Copy, Debug, Default, emu_snap::Snap)]
pub struct Irq { pub now: u64, pulse: (u64, u64), next: (u64, u64), pub hold: bool }
/// The line's rest between two pulses, and the steps a board looks at it in
/// (`board_kit::SLOW_PARTS_STEP_NS`): a queued pulse covers whole ones.
const IRQ_STEP_NS: u64 = 1_000_000;
impl Irq {
    /// A low pulse of `width_ns` from now, or after the one that lasts.
    pub fn pulse(&mut self, width_ns: u64) {
        if self.now >= self.next.0 { if self.now < self.next.1 { self.pulse = self.next; } self.next = (0, 0); }
        if self.now >= self.pulse.1 { if self.next == (0, 0) { self.pulse = (self.now, self.now + width_ns.max(1)); } return; }
        if self.next != (0, 0) { return; }          // the pulse that waits tells of this too
        let start = self.pulse.1.next_multiple_of(IRQ_STEP_NS) + IRQ_STEP_NS;
        self.next = (start, start + width_ns.next_multiple_of(IRQ_STEP_NS).max(IRQ_STEP_NS));
    }
    pub fn low(&self) -> bool { self.hold || (self.pulse.0..self.pulse.1).contains(&self.now) || (self.next.0..self.next.1).contains(&self.now) }
    pub fn clear(&mut self) { (self.pulse, self.next) = ((0, 0), (0, 0)); self.hold = false; }
}

/// The path of one finger from press to lift, for chips that report swipes, clicks and long
/// presses. The thresholds are the caller's: the chips' datasheets do not give them.
#[derive(Clone, Copy, Debug, Default, emu_snap::Snap)]
pub struct Stroke { pub start: (u16, u16), pub last: (u16, u16), pub t0: u64, pub active: bool }
#[derive(Clone, Copy, Debug, PartialEq, Eq, emu_snap::Snap)]
pub enum Swipe { Up, Down, Left, Right }
impl Stroke {
    pub fn press(&mut self, x: u16, y: u16, now: u64) { *self = Stroke { start: (x, y), last: (x, y), t0: now, active: true }; }
    pub fn moved(&mut self, x: u16, y: u16) { if self.active { self.last = (x, y); } }
    /// The swipe the stroke so far makes, when it went further than `min` along one axis.
    /// Screen coordinates: y grows downwards, so a finger moving to smaller y swipes up.
    pub fn swipe(&self, min: u16) -> Option<Swipe> {
        let dx = self.last.0 as i32 - self.start.0 as i32;
        let dy = self.last.1 as i32 - self.start.1 as i32;
        if dx.abs().max(dy.abs()) < min as i32 { return None; }
        Some(if dx.abs() > dy.abs() { if dx > 0 { Swipe::Right } else { Swipe::Left } } else if dy > 0 { Swipe::Down } else { Swipe::Up })
    }
    pub fn held_ns(&self, now: u64) -> u64 { if self.active { now.saturating_sub(self.t0) } else { 0 } }
}

/// The register pointer of chips with 16-bit, big-endian register addresses (Goodix,
/// Hynitron's HYN series): the first two bytes of a write select the register, further bytes
/// are data for consecutive registers; reads continue from the pointer.
#[derive(Default, Clone, Copy, Debug, emu_snap::Snap)]
pub struct Reg16 { pub ptr: u16, n: u8 }
impl Reg16 {
    pub fn start(&mut self, read: bool) { if !read { self.n = 0; } }
    /// `Some(reg)` when `b` is data for `reg` (the pointer then moves on), `None` while the
    /// address is being written.
    pub fn write(&mut self, b: u8) -> Option<u16> {
        match self.n {
            0 => { self.ptr = (b as u16) << 8; self.n = 1; None }
            1 => { self.ptr |= b as u16; self.n = 2; None }
            _ => { let r = self.ptr; self.ptr = self.ptr.wrapping_add(1); Some(r) }
        }
    }
    /// Bytes of the address written since the last write-addressed start.
    pub fn address_bytes(&self) -> u8 { self.n.min(2) }
    pub fn next(&mut self) -> u16 { let r = self.ptr; self.ptr = self.ptr.wrapping_add(1); r }
}

#[cfg(test)]
pub(crate) mod test_bus {
    //! Driver-style transactions against an `I2cDevice`, as the reference drivers issue them.
    use esp_periph::i2c::I2cDevice;
    /// Write `bytes` in one transaction; false when the chip did not acknowledge its address.
    pub fn write(d: &mut impl I2cDevice, bytes: &[u8]) -> bool {
        if !d.start(false) { d.stop(); return false; }
        for &b in bytes { d.write(b); }
        d.stop();
        true
    }
    /// Write `addr`, repeated start, read `n` bytes (`writeThenRead`, `esp_lcd_panel_io_rx_param`).
    pub fn read(d: &mut impl I2cDevice, addr: &[u8], n: usize) -> Option<Vec<u8>> {
        if !d.start(false) { d.stop(); return None; }
        for &b in addr { d.write(b); }
        if !d.start(true) { d.stop(); return None; }
        let v = (0..n).map(|_| d.read()).collect();
        d.stop();
        Some(v)
    }
    /// A read-addressed transaction without a register address.
    pub fn read_only(d: &mut impl I2cDevice, n: usize) -> Option<Vec<u8>> {
        if !d.start(true) { d.stop(); return None; }
        let v = (0..n).map(|_| d.read()).collect();
        d.stop();
        Some(v)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn strokes_name_their_direction_in_screen_coordinates() {
        let mut s = Stroke::default();
        s.press(100, 100, 0);
        s.moved(100, 40);
        assert_eq!(s.swipe(30), Some(Swipe::Up));
        s.moved(160, 110);
        assert_eq!(s.swipe(30), Some(Swipe::Right));
        s.moved(110, 105);
        assert_eq!(s.swipe(30), None);
    }
    #[test]
    fn an_irq_pulse_ends_by_itself() {
        let mut q = Irq::default();
        q.now = 1000; q.pulse(500);
        assert!(q.low());
        q.now = 1500;
        assert!(!q.low());
    }
}

#[cfg(test)]
mod irq_tests {
    use super::Irq;
    #[test]
    fn what_happens_while_the_line_is_low_gets_an_edge_of_its_own() {
        let mut i = Irq { now: 5_300_000, ..Irq::default() };
        i.pulse(1_000_000);
        assert!(i.low());
        i.pulse(1_000_000);
        i.pulse(1_000_000);
        let levels: Vec<bool> = (6..14).map(|ms| { i.now = ms * 1_000_000; i.low() }).collect();
        assert_eq!(levels, [true, false, true, false, false, false, false, false], "one pulse, a rest, one more");
        i.pulse(100);
        assert!(i.low());
        i.now += 1_000_000;
        assert!(!i.low());
    }
}
