//! What firmware sees of the ATK-DNESP32S3-BOX0's wiring, built from its `device.toml`.
use board_kit::Board;
use esp_soc::board::BoardModel;
use esp_soc::json::parse_json;

fn board() -> Board { (alientek::devices().into_iter().find(|d| d.id() == "atk-dnesp32s3-box0").unwrap().build)() }

/// The middle key pulls GPIO 4 up while held; the charger's status reads low (on USB).
#[test]
fn the_middle_key_is_active_high() {
    let mut b = board();
    assert!(b.input_levels().contains(&(4, false)));
    assert!(b.input_levels().contains(&(48, false)));
    b.host_command(&parse_json(r#"{"t":"key","name":"m","down":true}"#).unwrap()).unwrap();
    assert!(b.input_levels().contains(&(4, true)));
}
