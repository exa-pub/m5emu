//! What firmware sees of the T-Deck's keyboard, built from its `device.toml`: a key pressed on the
//! page is read from the keyboard's C3 at 0x55.
use board_kit::Board;
use esp_soc::board::BoardModel;
use esp_soc::json::parse_json;

fn board() -> Board { (lilygo::devices().into_iter().find(|d| d.id() == "t-deck").unwrap().build)() }

#[test]
fn a_key_on_the_page_is_read_at_0x55() {
    let mut b = board();
    b.host_command(&parse_json(r#"{"t":"key","name":"h","down":true}"#).unwrap()).unwrap();
    let mut kb = b.i2c_devices().into_iter().find(|(bus, a, _)| *bus == 0 && *a == 0x55).unwrap().2;
    kb.start(true);
    assert_eq!(kb.read(), b'h');
}
