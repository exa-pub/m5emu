//! What firmware sees of the Xingzhi Metal 1.54's wiring, built from its `device.toml`: the
//! touch keys below the glass are points the CST816D reports.
use board_kit::Board;
use esp_soc::board::BoardModel;
use esp_soc::json::parse_json;

fn board() -> Board { (nologo::devices().into_iter().find(|d| d.id() == "xingzhi-metal-1.54").unwrap().build)() }

#[test]
fn the_touch_keys_are_points_below_the_glass() {
    let mut b = board();
    b.host_command(&parse_json(r#"{"t":"key","name":"talk","down":true}"#).unwrap()).unwrap();
    assert_eq!(b.touch.as_ref().unwrap().chip.lock().unwrap().touches(), vec![(0, 40, 600)]);
    b.host_command(&parse_json(r#"{"t":"key","name":"talk","down":false}"#).unwrap()).unwrap();
    assert!(b.touch.as_ref().unwrap().chip.lock().unwrap().touches().is_empty());
}
