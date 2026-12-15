use crate::periph::Peripherals;
use esp_soc::{board::{I80Pins, SpiPins}, pins::ChipPins};

impl Peripherals {
    pub(crate) fn i2c_pin(&self, signal: usize) -> Option<u8> { ChipPins::S3.routes(&self.gpio, &self.io_mux).i2c_pin(signal) }
    /// GP-SPI2 (FSPI) has IO_MUX pins of its own besides the matrix; GP-SPI3 only the matrix
    /// (SPI3_CLK 66, SPI3_Q 67, SPI3_D 68, SPI3_CS0..2 71..73; 0x1ff is no signal).
    pub(crate) fn spi_pins(&self, host: u8) -> SpiPins {
        let routes = ChipPins::S3.routes(&self.gpio, &self.io_mux);
        if host == 3 { return routes.spi_pins(&self.spi3, [66, 67, 68, 71, 72, 73, 0x1ff, 0x1ff, 0x1ff], 256, &[]); }
        routes.spi_pins(&self.spi2, [101, 102, 103, 110, 111, 112, 113, 114, 115], 256, &[(4, 12, 11, 13, &[10]), (2, 36, 35, 37, &[34])])
    }
    /// Pads an SPI controller drives as a chip select through the GPIO matrix or its IO_MUX
    /// function (SPI3_CS0..2 71..73, FSPICS0..5 110..115; FSPICS0 natively on GPIO10 and
    /// GPIO34). Between transactions they idle at the inactive level, high, whatever GPIO_OUT
    /// holds for them. A chip select made active-high (SPI_MISC.MASTER_CS_POL) is not modelled.
    pub(crate) fn spi_cs_pads(&self) -> u64 {
        let routes = ChipPins::S3.routes(&self.gpio, &self.io_mux);
        let mut mask = 0;
        for pin in 0..49usize {
            let sel = self.gpio.func_out_sel[pin] & 0x1ff;
            let matrix = matches!(sel, 71..=73 | 110..=115) && routes.matrix_output(pin, sel);
            let native = (pin == 10 && routes.function(pin, 4)) || (pin == 34 && routes.function(pin, 2));
            if matrix || native { mask |= 1 << pin; }
        }
        mask
    }
    /// The pads LCD_CAM drives in i80 mode through the GPIO matrix (it has no IO_MUX function):
    /// LCD_PCLK 154 (WR), LCD_DC 153, LCD_CS 132, LCD_DATA_OUT0..15 133..148 (IDF v5.5
    /// soc/esp32s3/include/soc/gpio_sig_map.h). A pad whose output is inverted in the matrix
    /// (a chip select made active high) is taken as not carrying the signal.
    pub(crate) fn lcd_i80_pins(&self) -> I80Pins {
        let routes = ChipPins::S3.routes(&self.gpio, &self.io_mux);
        let mut pins = I80Pins::default();
        for pin in 0..49usize {
            if routes.matrix_output(pin, 154) { pins.wr |= 1 << pin; }
            if routes.matrix_output(pin, 153) { pins.dc |= 1 << pin; }
            if routes.matrix_output(pin, 132) { pins.cs |= 1 << pin; }
            for k in 0..16 { if pins.data[k] == u8::MAX && routes.matrix_output(pin, 133 + k as u32) { pins.data[k] = pin as u8; } }
        }
        pins
    }
    /// GP-SPI2 or GP-SPI3
    pub(crate) fn gpspi(&mut self, host: u8) -> &mut esp_periph::GpSpi { if host == 3 { &mut self.spi3 } else { &mut self.spi2 } }
}
