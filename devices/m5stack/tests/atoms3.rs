//! What firmware sees of the AtomS3 family's wiring, built from its `device.toml`.
use board_kit::Board;
use esp_soc::board::BoardModel;

fn atoms3() -> Board { (m5stack::devices().into_iter().find(|d| d.id() == "atoms3").unwrap().build)() }
fn atoms3r() -> Board { (m5stack::devices().into_iter().find(|d| d.id() == "atoms3r").unwrap().build)() }

#[test]
fn the_atoms3_backlight_follows_its_pin() {
    let mut b = atoms3();
    b.gpio_output_at(0, &[], 1 << 16, 1 << 16);
    assert_eq!(b.rails.backlight, 1.0);
}

#[test]
fn the_atoms3r_finds_the_bmm150_behind_the_bmi270() {
    let mut b = atoms3r();
    let addrs: Vec<u8> = b.i2c_devices().into_iter().filter(|(bus, _, _)| *bus == 0).map(|(_, a, _)| a).collect();
    assert_eq!(addrs, vec![0x68, 0x30], "the BMM150 is not on the SoC's bus");
}
