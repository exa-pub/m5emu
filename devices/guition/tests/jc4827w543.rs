//! What firmware sees of the JC4827W543's touch panels, built from its `device.toml`.
use board_kit::Board;
use esp_soc::board::BoardModel;

const PIN_TOUCH_INT: u8 = 3;
const PIN_TOUCH_RST: u8 = 38;

fn board(id: &str) -> Board { (guition::devices().into_iter().find(|d| d.id() == id).unwrap().build)() }

/// The GT911 answers at 0x5D when INT was low as its reset ended (xiaozhi drives it so).
#[test]
fn the_gt911_latches_0x5d_from_int_low() {
    let mut b = board("jc4827w543");
    b.gpio_output_at(0, &[], 1 << PIN_TOUCH_RST | 1 << PIN_TOUCH_INT, 0);   // reset and INT low
    b.gpio_output_at(1, &[], 1 << PIN_TOUCH_RST | 1 << PIN_TOUCH_INT, 1 << PIN_TOUCH_RST);
    let mut at = |addr: u8| { let mut d = b.i2c_devices().into_iter().find(|(bus, a, _)| *bus == 0 && *a == addr).unwrap().2; let ok = d.start(false); d.stop(); ok };
    assert!(at(0x5d));
    assert!(!at(0x14));
    assert!(board("jc4827w543n").touch.is_none());
}
