//! What firmware sees of the Cardputers' keyboards, built from their `device.toml`: the
//! original's matrix scanned through the 74HC138 (the `matrix` hook), the Adv's keys on the
//! TCA8418 as M5Cardputer reads them.
use board_kit::Board;
use esp_soc::board::BoardModel;
use esp_soc::json::parse_json;
use m5stack::cardputer::matrix;

const ADDRESS: [u8; 3] = [8, 9, 11];
const INPUTS: [u8; 7] = [13, 15, 3, 4, 5, 6, 7];
const PIN_ADV_KEY_INT: u8 = 11;

fn board(id: &str) -> Board { (m5stack::devices().into_iter().find(|d| d.id() == id).unwrap().build)() }

fn select(b: &mut Board, line: u8) {
    let mask = ADDRESS.iter().fold(0u64, |m, &p| m | 1 << p);
    let level = ADDRESS.iter().enumerate().fold(0u64, |m, (k, &p)| m | (((line >> k) & 1) as u64) << p);
    b.gpio_output_at(0, &[], mask, level);
}

/// xiaozhi's Scan: line by line through the decoder, the inputs low where a key is held.
#[test]
fn the_matrix_scans_like_the_driver() {
    let mut b = board("cardputer");
    b.host_command(&parse_json(r#"{"t":"key","name":"q","down":true}"#).unwrap()).unwrap();
    let (line, j) = matrix(1, 1);
    assert_eq!((line, j), (2, 0));
    for l in 0..8u8 {
        select(&mut b, l);
        let low: Vec<u8> = b.input_levels().iter().filter(|&&(p, v)| INPUTS.contains(&p) && !v).map(|&(p, _)| p).collect();
        assert_eq!(low, if l as usize == line { vec![INPUTS[j]] } else { vec![] }, "line {l}");
    }
}

/// M5Cardputer's reader decodes the TCA8418's event back to the key pressed on the page.
#[test]
fn an_adv_key_reaches_the_tca8418_as_m5cardputer_reads_it() {
    let mut b = board("cardputer-adv");
    let mut kp = b.i2c_devices().into_iter().find(|(bus, a, _)| *bus == 0 && *a == 0x34).unwrap().2;
    for (r, v) in [(0x1d, 0x7f), (0x1e, 0xff), (0x01, 0x03)] { kp.start(false); kp.write(r); kp.write(v); kp.stop(); }
    assert!(b.input_levels().contains(&(PIN_ADV_KEY_INT, true)));
    b.host_command(&parse_json(r#"{"t":"key","name":"slash","down":true}"#).unwrap()).unwrap();
    assert!(b.input_levels().contains(&(PIN_ADV_KEY_INT, false)), "INT asserted");
    kp.start(false); kp.write(0x04); kp.start(true); let ev = kp.read(); kp.stop();
    assert_eq!(ev & 0x80, 0x80);
    // TCA8418KeyboardReader: raw row/col from the key number, then remap
    let n = (ev & 0x7f) - 1;
    let (raw_row, raw_col) = (n / 10, n % 10);
    let (row, col) = ((raw_col + 4) % 4, raw_row * 2 + (raw_col > 3) as u8);
    assert_eq!((row, col), (3, 12), "slash is row 3, column 12");
}
