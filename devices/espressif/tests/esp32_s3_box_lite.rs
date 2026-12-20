//! What firmware sees of the ESP32-S3-BOX-Lite's keys, built from its `device.toml`.
use esp_soc::board::BoardModel;
use esp_soc::json::parse_json;

const PIN_LADDER: u8 = 1;

#[test]
fn the_keys_pull_the_ladder_down() {
    let mut b = (espressif::devices().into_iter().find(|d| d.id() == "esp32-s3-box-lite").unwrap().build)();
    assert_eq!(b.analog_levels(), vec![(PIN_LADDER, 3.3)]);
    b.host_command(&parse_json(r#"{"t":"key","name":"enter","down":true}"#).unwrap()).unwrap();
    assert_eq!(b.analog_levels(), vec![(PIN_LADDER, 1.98)]);
    b.host_command(&parse_json(r#"{"t":"key","name":"enter","down":false}"#).unwrap()).unwrap();
    assert_eq!(b.analog_levels(), vec![(PIN_LADDER, 3.3)]);
}
