//! An I2C bus of a board: two pins and the chips on them. Firmware reaches the chips through
//! whichever controller it routes to those pins, or by toggling the pins itself — the bus
//! hands out an endpoint of every chip for each way in.
use crate::softi2c::SoftI2c;
use crate::Shared;
use chips::OnBus;
use esp_periph::audit::{self, Mutation};
use esp_periph::i2c::I2cDevice;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

type Endpoint = Box<dyn I2cDevice>;

/// An endpoint that notes when firmware talked to its chip, so that the board looks at what
/// the chips drive (rails, interrupt lines) right after a transfer rather than on a timer. It
/// is also where the audit's coverage counts the transfers a chip acknowledged, by the chip
/// model's type, and where its I2C mutations act (`esp_periph::audit`).
#[derive(emu_snap::Snap)]
struct Noted<D> { inner: D, touched: Arc<AtomicBool>, #[snap(skip)] chip: &'static str }
impl<D: I2cDevice> I2cDevice for Noted<D> {
    fn pins(&self) -> Option<(u8, u8)> { self.inner.pins() }
    fn start(&mut self, read: bool) -> bool {
        if audit::mutated(Mutation::I2cAbsent) { return false; }
        let ack = self.inner.start(read);
        if ack && audit::coverage() { audit::note_part(self.chip, 1); }
        ack
    }
    fn write(&mut self, b: u8) -> bool { self.touched.store(true, Ordering::Relaxed); self.inner.write(b) }
    fn read(&mut self) -> u8 {
        self.touched.store(true, Ordering::Relaxed);
        let b = self.inner.read();
        if audit::mutated(Mutation::I2cCorrupt) { !b } else { b }
    }
    fn stop(&mut self) { self.inner.stop() }
}

/// Whether a chip on the bus is supplied: the wiring sets it from the rail that feeds the chip
/// (`I2cBus::chip_powered`). An unsupplied chip does not acknowledge its address.
pub type PowerGate = Arc<AtomicBool>;
/// A gate, supplied or not at the start.
pub fn power_gate(on: bool) -> PowerGate { Arc::new(AtomicBool::new(on)) }

/// An endpoint of a chip behind a supply switch: while the gate is off the address goes
/// unacknowledged and nothing reaches the chip.
#[derive(emu_snap::Snap)]
struct Gated<D> { inner: D, gate: PowerGate }
impl<D: I2cDevice> I2cDevice for Gated<D> {
    fn pins(&self) -> Option<(u8, u8)> { self.inner.pins() }
    fn start(&mut self, read: bool) -> bool { self.gate.load(Ordering::Relaxed) && self.inner.start(read) }
    fn write(&mut self, b: u8) -> bool { self.gate.load(Ordering::Relaxed) && self.inner.write(b) }
    fn read(&mut self) -> u8 { if self.gate.load(Ordering::Relaxed) { self.inner.read() } else { 0xff } }
    fn stop(&mut self) { if self.gate.load(Ordering::Relaxed) { self.inner.stop() } }
}

#[derive(emu_snap::Snap)]
pub struct I2cBus {
    pub sda: u8,
    pub scl: u8,
    #[snap(skip)]
    makers: Vec<(u8, Box<dyn Fn() -> Endpoint>)>,
    /// each chip's model type and whether a supply gate is in front of it, in `makers` order
    #[snap(skip)]
    kinds: Vec<(&'static str, bool)>,
    soft: SoftI2c,
    soft_devices: Vec<(u8, Endpoint)>,
    touched: Arc<AtomicBool>,
}

impl I2cBus {
    pub fn new(sda: u8, scl: u8) -> Self { I2cBus { sda, scl, makers: Vec::new(), kinds: Vec::new(), soft: SoftI2c::new(), soft_devices: Vec::new(), touched: Arc::new(AtomicBool::new(false)) } }
    /// Put a chip on the bus at a 7-bit address. The board keeps its own handle on the chip.
    pub fn chip<T: I2cDevice + 'static>(mut self, addr: u8, chip: &Shared<T>) -> Self {
        let (chip, pins, touched, name) = (chip.clone(), Some((self.sda, self.scl)), self.touched.clone(), std::any::type_name::<T>());
        self.soft_devices.push((addr, Box::new(Noted { inner: OnBus { chip: chip.clone(), pins }, touched: touched.clone(), chip: name })));
        self.makers.push((addr, Box::new(move || Box::new(Noted { inner: OnBus { chip: chip.clone(), pins }, touched: touched.clone(), chip: name }))));
        self.kinds.push((name, false));
        self
    }
    /// A chip that answers only while `gate` says its supply is on.
    pub fn chip_powered<T: I2cDevice + 'static>(mut self, addr: u8, chip: &Shared<T>, gate: &PowerGate) -> Self {
        let (chip, pins, touched, gate, name) = (chip.clone(), Some((self.sda, self.scl)), self.touched.clone(), gate.clone(), std::any::type_name::<T>());
        self.soft_devices.push((addr, Box::new(Gated { inner: Noted { inner: OnBus { chip: chip.clone(), pins }, touched: touched.clone(), chip: name }, gate: gate.clone() })));
        self.makers.push((addr, Box::new(move || Box::new(Gated { inner: Noted { inner: OnBus { chip: chip.clone(), pins }, touched: touched.clone(), chip: name }, gate: gate.clone() }))));
        self.kinds.push((name, true));
        self
    }
    pub fn addresses(&self) -> Vec<u8> { self.makers.iter().map(|m| m.0).collect() }
    /// The chips: (address, the model's type, behind a supply gate).
    pub fn chips(&self) -> Vec<(u8, &'static str, bool)> { self.makers.iter().zip(&self.kinds).map(|(m, k)| (m.0, k.0, k.1)).collect() }
    /// Endpoints for hardware controller `controller`: (controller, address, device).
    pub fn endpoints(&self, controller: u8, out: &mut Vec<(u8, u8, Endpoint)>) {
        for (addr, make) in &self.makers { out.push((controller, *addr, make())); }
    }
    /// The lines as GPIOs drive them (true = released). Returns the chips' new hold on SDA when
    /// it changed: `Some(true)` = pulled low, `Some(false)` = released.
    pub fn lines(&mut self, scl: bool, sda: bool) -> Option<bool> {
        if (scl, sda) == (self.soft.scl, self.soft.sda) { return None; }
        self.soft.lines(scl, sda, &mut self.soft_devices)
    }
    /// True once after a chip on this bus was written to or read.
    pub fn take_touched(&self) -> bool { self.touched.swap(false, Ordering::Relaxed) }
    pub fn soft_transactions(&self) -> u64 { self.soft.transactions }
}
