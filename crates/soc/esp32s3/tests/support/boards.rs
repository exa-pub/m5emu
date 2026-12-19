//! Boards for the SoC's own tests: generic stand-ins that drive the board interface
//! (`esp_soc::board::BoardModel`) the way a device's board does, without being any device.
//! Included by `src/bus/tests.rs` and `tests/machine.rs` (`#[path]`). The devices themselves are
//! `board_kit::Board`s in `devices/`.
#![allow(dead_code)]
use esp_soc::board::{BoardEdge, BoardModel, VirtualCycle};

/// A periodic output (a panel's tearing effect) and an active-low interrupt line (a touch
/// controller's) the board drives, with chips at fixed I2C addresses.
pub const PIN_PERIODIC: u8 = 13;
pub const PIN_TOUCH_INT: u8 = 21;
pub const I2C_ADDRESSES: [u8; 5] = [0x15, 0x20, 0x34, 0x51, 0x6b];
/// Half the period of `PIN_PERIODIC`: 120 Hz at 240 MHz.
pub const PERIODIC_HALF: VirtualCycle = 240_000_000 / 120;

/// A board whose inputs change on their own: `PIN_PERIODIC` toggles every `PERIODIC_HALF`
/// cycles from high at reset, and a touch pulls `PIN_TOUCH_INT` low one cycle after the touch
/// (high again on release); a burst of touches keeps the first edge and the final level.
#[derive(emu_snap::Snap)]
pub struct EdgeBoard {
    cycle: VirtualCycle,
    next_periodic: Option<VirtualCycle>,
    periodic_level: bool,
    touch_level: bool,
    pending_touch: Option<(VirtualCycle, bool)>,
    pending_final: Option<bool>,
    edges: Vec<BoardEdge>,
}

impl EdgeBoard {
    pub fn new() -> Self {
        EdgeBoard { cycle: 0, next_periodic: Some(PERIODIC_HALF), periodic_level: true, touch_level: true,
                    pending_touch: None, pending_final: None, edges: Vec::new() }
    }
    fn queue_touch(&mut self, cycle: VirtualCycle, down: bool) {
        let level = !down;
        let queued = self.pending_final.or(self.pending_touch.map(|(_, l)| l)).unwrap_or(self.touch_level);
        if level != queued {
            match self.pending_touch {
                Some((_, first)) if level == first => self.pending_final = None,
                Some(_) => self.pending_final = Some(level),
                None => self.pending_touch = Some((cycle.max(self.cycle).saturating_add(1), level)),
            }
        }
    }
}

impl BoardModel for EdgeBoard {
    fn name(&self) -> &'static str { "edge-test" }
    fn i2c_devices(&mut self) -> Vec<(u8, u8, Box<dyn esp_periph::i2c::I2cDevice>)> {
        I2C_ADDRESSES.iter().map(|&a| (0, a, Box::new(esp_periph::i2c::Reg8Device::new("stub", &[])) as Box<dyn esp_periph::i2c::I2cDevice>)).collect()
    }
    fn input_levels(&self) -> Vec<(u8, bool)> { vec![(PIN_PERIODIC, self.periodic_level), (PIN_TOUCH_INT, self.touch_level)] }
    fn touch(&mut self, _x: u16, _y: u16, down: bool) { self.queue_touch(self.cycle, down); }
    fn touch_at(&mut self, cycle: VirtualCycle, _x: u16, _y: u16, down: bool) { self.queue_touch(cycle, down); }
    fn next_deadline(&self) -> Option<VirtualCycle> {
        match (self.next_periodic, self.pending_touch.map(|(c, _)| c)) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        }
    }
    fn advance_to(&mut self, cycle: VirtualCycle) {
        while let Some(deadline) = self.next_deadline().filter(|&d| d <= cycle) {
            if self.next_periodic == Some(deadline) {
                self.periodic_level = !self.periodic_level;
                self.edges.push(BoardEdge { cycle: deadline, pin: PIN_PERIODIC, level: self.periodic_level });
                self.next_periodic = deadline.checked_add(PERIODIC_HALF);
            }
            if self.pending_touch.is_some_and(|(c, _)| c == deadline) {
                let (_, level) = self.pending_touch.take().unwrap();
                self.touch_level = level;
                self.edges.push(BoardEdge { cycle: deadline, pin: PIN_TOUCH_INT, level });
                match self.pending_final.take() {
                    Some(last) if last != level => self.pending_touch = Some((deadline.saturating_add(1), last)),
                    _ => {}
                }
            }
        }
        self.cycle = self.cycle.max(cycle);
    }
    fn take_edges(&mut self) -> Vec<BoardEdge> { std::mem::take(&mut self.edges) }
}

/// Keys and a rotary encoder on pins, by name: `btn1` on 17, the encoder's CLK 5 and DT 4.
#[derive(emu_snap::Snap)]
pub struct KeyBoard;
impl BoardModel for KeyBoard {
    fn name(&self) -> &'static str { "keys-test" }
    fn named_pin(&self, name: &str) -> Option<u8> { (name == "btn1").then_some(17) }
    fn encoder(&self) -> Option<(u8, u8)> { Some((5, 4)) }
}

/// A camera that shows the picture it was given (its preview scaled by nearest pixel).
#[derive(emu_snap::Snap, Default)]
pub struct PictureCamera { picture: Option<esp_soc::picture::Picture> }
impl BoardModel for PictureCamera {
    fn name(&self) -> &'static str { "camera-test" }
    fn set_camera_picture(&mut self, p: esp_soc::picture::Picture) -> Result<(), &'static str> { self.picture = Some(p); Ok(()) }
    fn camera_preview(&self, w: u32, h: u32) -> Option<Vec<u8>> {
        let p = self.picture.as_ref()?;
        let mut out = Vec::with_capacity((w * h * 3) as usize);
        for y in 0..h as u64 {
            for x in 0..w as u64 {
                let o = ((y * p.h as u64 / h as u64) * p.w as u64 + x * p.w as u64 / w as u64) as usize * 3;
                out.extend_from_slice(&p.rgb[o..o + 3]);
            }
        }
        Some(out)
    }
}
