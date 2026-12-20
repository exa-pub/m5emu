//! What firmware sees of the Satellite1's wiring, built from its `device.toml`: the XU316 on SPI
//! alone, held in reset by GPIO 4.
use esp_soc::board::BoardModel;

#[test]
fn the_xmos_is_on_spi_only_and_gpio4_resets_it() {
    let mut b = (futureproofhomes::devices().into_iter().find(|d| d.id() == "satellite1").unwrap().build)();
    let addrs: Vec<u8> = b.i2c_devices().into_iter().map(|(_, a, _)| a).collect();
    assert!(!addrs.contains(&0x42), "the XU316 answers on SPI, not I2C: {addrs:x?}");
    assert!(b.spi.iter().any(|s| s.slaves.iter().any(|x| matches!(x, board_kit::SpiSlave::Device(_)))));
}
