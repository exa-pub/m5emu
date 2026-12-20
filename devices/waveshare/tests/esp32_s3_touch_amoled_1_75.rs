//! What firmware sees of the ESP32-S3-Touch-AMOLED-1.75 and 1.75C, built from their
//! `device.toml`: the PWR key on the expander's EXIO4 or on GPIO3, the touch mirrored.
use board_kit::Board;
use esp_soc::board::BoardModel;

const PIN_PWR_KEY_175C: u8 = 3;
const EXIO_PWR_KEY: u8 = 4;

fn board(id: &str) -> Board { (waveshare::devices().into_iter().find(|d| d.id() == id).unwrap().build)() }

#[test]
fn the_pwr_key_reaches_the_expander_on_the_175_and_gpio3_on_the_175c() {
    let press = |b: &mut Board| { b.host_command(&esp_soc::json::parse_json(r#"{"t":"key","name":"power","down":true}"#).unwrap()).unwrap(); b.advance_to(240_000_000 / 100); };
    let mut c = board("esp32-s3-touch-amoled-1.75c");
    press(&mut c);
    assert!(c.input_levels().contains(&(PIN_PWR_KEY_175C, true)));
    let mut b = board("esp32-s3-touch-amoled-1.75");
    press(&mut b);
    let mut d = b.i2c_devices().into_iter().find(|(bus, a, _)| *bus == 0 && *a == 0x20).unwrap().2;
    d.start(false); d.write(0x00); d.start(true);
    assert_ne!(d.read() & 1 << EXIO_PWR_KEY, 0, "EXIO4 high while the key is held");
}

#[test]
fn touch_is_mirrored_in_both_axes() {
    let mut b = board("esp32-s3-touch-amoled-1.75");
    b.touch(10, 20, true);
    let t = b.touch.as_ref().unwrap();
    assert_eq!(t.panel_point(10, 20), (455, 445));
}
