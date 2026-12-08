//! An I2C bus of a board: two pins and the chips on them. Firmware reaches the chips through
//! whichever controller it routes to those pins, or by toggling the pins itself — the bus
//! hands out an endpoint of every chip for each way in.
use crate::softi2c::SoftI2c;
use crate::Shared;
use chips::OnBus;
use esp_periph::i2c::I2cDevice;

type Endpoint = Box<dyn I2cDevice>;

pub struct I2cBus {
    pub sda: u8,
    pub scl: u8,
    makers: Vec<(u8, Box<dyn Fn() -> Endpoint>)>,
    soft: SoftI2c,
    soft_devices: Vec<(u8, Endpoint)>,
}

impl I2cBus {
    pub fn new(sda: u8, scl: u8) -> Self { I2cBus { sda, scl, makers: Vec::new(), soft: SoftI2c::new(), soft_devices: Vec::new() } }
    /// Put a chip on the bus at a 7-bit address. The board keeps its own handle on the chip.
    pub fn chip<T: I2cDevice + 'static>(mut self, addr: u8, chip: &Shared<T>) -> Self {
        let (chip, pins) = (chip.clone(), Some((self.sda, self.scl)));
        self.soft_devices.push((addr, Box::new(OnBus { chip: chip.clone(), pins })));
        self.makers.push((addr, Box::new(move || Box::new(OnBus { chip: chip.clone(), pins }))));
        self
    }
    pub fn addresses(&self) -> Vec<u8> { self.makers.iter().map(|m| m.0).collect() }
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
    pub fn soft_transactions(&self) -> u64 { self.soft.transactions }
}
