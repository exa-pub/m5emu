//! What firmware sees of the ESP32-S3-RGB-Matrix's wiring, built from its `device.toml`: the
//! chips on I2C and the HUB75 panel the LCD's stream lights.
use board_kit::Board;
use chips::display::hub75::line;
use esp_soc::board::{BoardModel, I80Pins};

/// The HUB75 connector: R1 G1 B1 R2 G2 B2, A B C D E, LAT, OE, CLK
const HUB75_PINS: [u8; 14] = [4, 5, 6, 7, 15, 16, 18, 8, 3, 42, 9, 40, 2, 41];

fn board() -> Board { (waveshare::devices().into_iter().find(|d| d.id() == "esp32-s3-rgb-matrix").unwrap().build)() }

#[test]
fn every_chip_answers_on_the_bus() {
    let mut b = board();
    let addrs: Vec<u8> = BoardModel::i2c_devices(&mut b).into_iter().map(|(_, a, _)| a).collect();
    for a in [0x18, 0x40, 0x51, 0x6b, 0x70] { assert!(addrs.contains(&a), "{a:#x}"); }
}

/// The LCD's data signals reach the panel by the pins the GPIO matrix routes them to, in
/// esp-hub75's order (`gdma_dma.cpp` `configure_gpio`: D0..D12 = R1 G1 B1 R2 G2 B2 A..E LAT OE,
/// WR = CLK), and the panel shows a red top row.
#[test]
fn the_lcd_stream_lights_the_panel() {
    let mut b = board();
    let mut pins = I80Pins { wr: 1 << HUB75_PINS[13], ..I80Pins::default() };
    for (k, &p) in HUB75_PINS[..13].iter().enumerate() { pins.data[k] = p; }
    assert!(b.lcd_stream_wanted(0));
    for _ in 0..3 {
        for row in 0..32u16 {
            // a row's data is shifted in while the row before it is shown, and latched at the end
            let shown = (row + 31) % 32;
            let mut words: Vec<u16> = (0..64).map(|_| shown << line::ADDR_SHIFT | if row == 0 { line::R1 } else { 0 }).collect();
            words[63] |= line::LAT;
            b.lcd_stream(0, &pins, &words);
        }
    }
    let (w, h, frame, _) = b.display().unwrap();
    assert_eq!((w, h), (64, 64));
    assert!(frame[..64].iter().all(|&px| px & 0xf800 == 0xf800), "{:04x}", frame[0]);
    assert!(frame[64..].iter().all(|&px| px == 0));
}
