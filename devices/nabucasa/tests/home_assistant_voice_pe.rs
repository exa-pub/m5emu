//! What firmware sees of the Voice PE's wiring, built from its `device.toml`: the mute switch on
//! GPIO3 and the XU316's reset on GPIO4.
use esp_soc::board::BoardModel;
use esp_soc::json::parse_json;

#[test]
fn the_mute_switch_toggles_gpio3_and_the_xmos_reset_follows_gpio4() {
    let mut b = (nabucasa::devices().into_iter().find(|d| d.id() == "home-assistant-voice-pe").unwrap().build)();
    assert!(b.input_levels().contains(&(3, false)));
    b.host_command(&parse_json(r#"{"t":"key","name":"mute","down":true}"#).unwrap()).unwrap();
    b.host_command(&parse_json(r#"{"t":"key","name":"mute","down":false}"#).unwrap()).unwrap();
    assert!(b.input_levels().contains(&(3, true)));
    b.gpio_output_at(0, &[], 1 << 4, 1 << 4);
    let mut x = b.i2c_devices().into_iter().find(|(bus, a, _)| *bus == 0 && *a == 0x42).unwrap().2;
    assert!(!x.start(false), "held in reset");
}
