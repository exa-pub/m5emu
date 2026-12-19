//! Every register the esp32c5's models handle against Espressif's description of it (reset value,
//! access type per bit): src/regspec.txt from scripts/regtruth.py, differences kept in
//! tests/regtruth.known with their reasons (esp_periph::regcheck).
use esp32c5::periph::Peripherals;

#[test]
fn registers_match_their_description() {
    esp_periph::regcheck::run_test(&|| Peripherals::new([0x24, 0x0a, 0xc4, 0, 0, 1], 0), include_str!("../src/regspec.txt"), env!("CARGO_MANIFEST_DIR"), "tests/regtruth.known");
}
