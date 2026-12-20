//! What firmware sees of the T-Display-S3's wiring, built from its `device.toml`: the ST7789 on
//! the S3's i80 bus, and the touch version's CST816.
use board_kit::Board;
use esp_soc::board::{BoardModel, I80Phase, I80Pins, I80Transfer};

const PIN_LCD_CS: u8 = 6;
const PIN_LCD_DC: u8 = 7;
const PIN_LCD_WR: u8 = 8;
const PIN_LCD_DATA: [u8; 8] = [39, 40, 41, 42, 45, 46, 47, 48];

fn board(id: &str) -> Board { (lilygo::devices().into_iter().find(|d| d.id() == id).unwrap().build)() }

/// esp_lcd's i80 routing of the factory example: WR, D/C, CS and D0..D7 through the matrix.
fn pins() -> I80Pins {
    let mut data = [u8::MAX; 16];
    data[..8].copy_from_slice(&PIN_LCD_DATA);
    I80Pins { wr: 1 << PIN_LCD_WR, dc: 1 << PIN_LCD_DC, cs: 1 << PIN_LCD_CS, data }
}
fn send(b: &mut Board, cmd: u8, params: &[u8]) {
    let words: Vec<u16> = params.iter().map(|&p| p as u16).collect();
    let phases = [I80Phase { dc: false, words: &[cmd as u16] }, I80Phase { dc: true, words: &words }];
    b.i80_transfer(&I80Transfer { pins: pins(), width: 8, phases: &phases });
}

#[test]
fn the_panel_takes_commands_and_pixels_from_the_i80_bus() {
    let mut b = board("t-display-s3");
    for (c, p) in [(0x11u8, &[][..]), (0x21, &[][..]), (0x3a, &[0x55][..]), (0x29, &[][..]), (0x2a, &[0, 35, 0, 35][..]), (0x2b, &[0, 0, 0, 0][..]), (0x2c, &[0xf8, 0x00][..])] { send(&mut b, c, p); }
    let (w, h, frame, _) = b.display().unwrap();
    assert_eq!((w, h), (170, 320));
    assert_eq!(frame[0], 0xf800, "the first pixel of the glass is RAM column 35");
}

#[test]
fn data_lines_routed_elsewhere_do_not_reach_the_panel() {
    let mut b = board("t-display-s3");
    let mut p = pins();
    p.data[0] = 3;
    // SLPOUT (11h) without D0 arrives as SLPIN (10h)
    b.i80_transfer(&I80Transfer { pins: p, width: 8, phases: &[I80Phase { dc: false, words: &[0x11] }] });
    assert!(b.panel().unwrap().status().sleeping);
    b.i80_transfer(&I80Transfer { pins: pins(), width: 8, phases: &[I80Phase { dc: false, words: &[0x11] }] });
    assert!(!b.panel().unwrap().status().sleeping);
}

#[test]
fn the_touch_version_has_its_cst816() {
    let mut b = board("t-display-s3-touch");
    assert!(b.i2c_devices().iter().any(|(_, a, _)| *a == 0x15));
}
