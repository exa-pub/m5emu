//! What firmware sees of the ReSpeaker Lite's mute, built from its `device.toml`: a low pulse on
//! GPIO4 toggles the XMOS's microphone mute (the `mute_toggle` hook), as the Mute button does.
use board_kit::Board;
use esp_periph::i2c::I2cDevice;
use esp_soc::board::BoardModel;
use esp_soc::json::parse_json;

const PIN_MUTE_TOGGLE: u8 = 4;
const XU316: u8 = 0x42;

fn board() -> Board { (seeed::devices().into_iter().find(|d| d.id() == "respeaker-lite").unwrap().build)() }
fn muted(b: &mut Board) -> u8 {
    let mut x: Box<dyn I2cDevice> = b.i2c_devices().into_iter().find(|(bus, a, _)| *bus == 0 && *a == XU316).unwrap().2;
    x.start(false); for v in [241u8, 0x81, 1] { x.write(v); } x.stop();
    x.start(true); let (_, m) = (x.read(), x.read()); x.stop();
    m
}

#[test]
fn a_low_pulse_on_gpio4_toggles_the_xmos_mute() {
    let mut b = board();
    b.gpio_output_at(0, &[], 1 << PIN_MUTE_TOGGLE, 0);
    b.gpio_output_at(1, &[], 1 << PIN_MUTE_TOGGLE, 1 << PIN_MUTE_TOGGLE);
    assert_eq!(muted(&mut b), 1);
    b.host_command(&parse_json(r#"{"t":"key","name":"mute","down":true}"#).unwrap()).unwrap();
    assert_eq!(muted(&mut b), 0, "the Mute button toggles it back");
}
