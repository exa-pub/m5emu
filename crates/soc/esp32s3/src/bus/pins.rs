use crate::periph::Peripherals;
use esp_soc::{board::SpiPins, pins::ChipPins};

impl Peripherals {
    pub(crate) fn i2c_pin(&self, signal: usize) -> Option<u8> { ChipPins::S3.routes(&self.gpio, &self.io_mux).i2c_pin(signal) }
    /// GP-SPI2 (FSPI) has IO_MUX pins of its own besides the matrix; GP-SPI3 only the matrix
    /// (SPI3_CLK 66, SPI3_Q 67, SPI3_D 68, SPI3_CS0..2 71..73; 0x1ff is no signal).
    pub(crate) fn spi_pins(&self, host: u8) -> SpiPins {
        let routes = ChipPins::S3.routes(&self.gpio, &self.io_mux);
        if host == 3 { return routes.spi_pins(&self.spi3, [66, 67, 68, 71, 72, 73, 0x1ff, 0x1ff, 0x1ff], 256, &[]); }
        routes.spi_pins(&self.spi2, [101, 102, 103, 110, 111, 112, 113, 114, 115], 256, &[(4, 12, 11, 13, &[10]), (2, 36, 35, 37, &[34])])
    }
    /// GPIO_ENABLE as the board sees it: the pins driven as plain GPIOs. A pin whose matrix
    /// output selects a peripheral signal (FUNC_OUT_SEL other than 256, e.g. a GP-SPI chip select)
    /// is driven by that peripheral, whatever GPIO_OUT holds for it, as on the ESP32.
    pub(crate) fn gpio_drive_enable(&self) -> u64 {
        let routes = ChipPins::S3.routes(&self.gpio, &self.io_mux);
        let mut enable = self.gpio.enable;
        let mut rest = enable;
        while rest != 0 {
            let pin = rest.trailing_zeros() as usize;
            rest &= rest - 1;
            if pin < self.gpio.func_out_sel.len() && routes.function(pin, 1) && self.gpio.func_out_sel[pin] & 0x1ff != 0x100 { enable &= !(1u64 << pin); }
        }
        enable
    }
    /// GP-SPI2 or GP-SPI3
    pub(crate) fn gpspi(&mut self, host: u8) -> &mut esp_periph::GpSpi { if host == 3 { &mut self.spi3 } else { &mut self.spi2 } }
}
