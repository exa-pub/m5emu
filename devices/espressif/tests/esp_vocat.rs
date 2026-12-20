//! What firmware sees of the ESP-VoCat's wiring, built from its `device.toml`: on V1.2 the codecs
//! answer on I2C only while GPIO 48 supplies them.
use board_kit::Board;
use esp_soc::board::BoardModel;

fn board(id: &str) -> Board { (espressif::devices().into_iter().find(|d| d.id() == id).unwrap().build)() }
fn answers(b: &mut Board) -> bool { let mut d = b.i2c_devices().into_iter().find(|(bus, a, _)| *bus == 0 && *a == 0x18).unwrap().2; let ack = d.start(false); d.stop(); ack }

#[test]
fn the_v12_codec_answers_only_while_supplied() {
    let mut b = board("esp-vocat");
    b.gpio_output_at(0, &[(48, false)], 1 << 48, 0);
    assert!(!answers(&mut b));
    b.gpio_output_at(1, &[(48, true)], 1 << 48, 1 << 48);
    assert!(answers(&mut b));
    assert!(answers(&mut board("esp-vocat-v1.0")), "V1.0's codec is always supplied");
}
