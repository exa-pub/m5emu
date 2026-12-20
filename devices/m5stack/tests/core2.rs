//! What firmware sees of the Core2's wiring, built from its `device.toml`: the panel's reset
//! through the power chip's GPIO4, the touch interrupt, the power key, and the v1.1's other
//! power chip with its current monitor.
use board_kit::Board;
use esp_periph::i2c::I2cDevice;
use esp_soc::board::{BoardModel, SpiPins, SpiTransfer};
use esp_soc::json::parse_json;

const PIN_LCD_CS: u8 = 5;
const PIN_LCD_DC: u8 = 15;
const PIN_SCLK: u8 = 18;
const PIN_MOSI: u8 = 23;
const PIN_MISO: u8 = 38;
const PIN_TOUCH_INT: u8 = 39;

fn board(id: &str) -> Board { (m5stack::devices().into_iter().find(|d| d.id() == id).unwrap().build)() }
fn endpoint(b: &mut Board, addr: u8) -> Box<dyn I2cDevice> { b.i2c_devices().into_iter().find(|(bus, a, _)| *bus == 1 && *a == addr).unwrap().2 }
fn i2c_write(b: &mut Board, addr: u8, reg: u8, v: u8) { let mut d = endpoint(b, addr); d.start(false); d.write(reg); d.write(v); d.stop(); b.advance_to(0); }
fn i2c_read(b: &mut Board, addr: u8, reg: u8) -> u8 { let mut d = endpoint(b, addr); d.start(false); d.write(reg); d.start(true); let v = d.read(); d.stop(); v }
fn lcd(b: &mut Board, dc: bool, bytes: &[u8]) -> Vec<u8> {
    b.gpio_changes(&[(PIN_LCD_DC, dc)]);
    let pins = SpiPins { sclk: 1 << PIN_SCLK, mosi: 1 << PIN_MOSI, miso: Some(PIN_MISO), cs: 1 << PIN_LCD_CS };
    b.spi_exchange(&SpiTransfer { host: 3, pins, pre: &[], pre_bits: 0, dummy_bits: 0, tx: bytes, tx_bits: bytes.len() * 8, rx_bits: 0, full_duplex: false, cs_keep: false })
}
fn command(b: &mut Board, text: &str) { b.host_command(&parse_json(text).unwrap()).unwrap(); }

#[test]
fn pixels_arrive_through_the_controller_and_reset_comes_from_the_pmic() {
    let mut b = board("core2-v1.3");
    i2c_write(&mut b, 0x34, 0x95, 0x84);                  // AXP192 GPIO4: open-drain output
    i2c_write(&mut b, 0x34, 0x96, 0x02);                  // high: out of reset
    for (dc, bytes) in [(false, &[0x11u8][..]), (false, &[0x29]), (false, &[0x21]), (false, &[0x36]), (true, &[0x08]), (false, &[0x3a]), (true, &[0x55]),
                        (false, &[0x2a]), (true, &[0, 0, 0, 0]), (false, &[0x2b]), (true, &[0, 0, 0, 0]), (false, &[0x2c]), (true, &[0xf8, 0x00])] { lcd(&mut b, dc, bytes); }
    assert_eq!(b.display().unwrap().2[0], 0xf800);
    i2c_write(&mut b, 0x34, 0x96, 0x00);                  // into reset: the panel forgets it was on
    assert!(b.rails.panel_reset && b.rails.touch_reset);
    assert_eq!(b.display().unwrap().2[0], 0);
}

#[test]
fn touch_pulls_int_low_and_the_power_key_switches_the_board_off() {
    let mut b = board("core2-v1.3");
    b.take_edges();
    b.touch(100, 262, true);
    assert!(b.take_edges().iter().any(|e| e.pin == PIN_TOUCH_INT && !e.level));
    assert_eq!(i2c_read(&mut b, 0x38, 0x02) & 0x0f, 1, "one finger");
    command(&mut b, r#"{"t":"key","name":"power","down":true}"#);
    b.advance_to(7 * board_kit::CYCLES_PER_SECOND);
    assert!(!b.powered());
    command(&mut b, r#"{"t":"key","name":"power","down":false}"#);
    command(&mut b, r#"{"t":"key","name":"power","down":true}"#);
    assert!(b.powered());
}

#[test]
fn v1_1_has_the_other_power_chip_and_its_rails() {
    let mut b = board("core2-v1.1");
    assert_eq!(i2c_read(&mut b, 0x34, 0x03), 0x4a);
    assert_eq!(i2c_read(&mut b, 0x40, 0xff), 0x32, "INA3221 die ID, high byte");
    assert!(b.rails.panel_reset && !b.rails.panel_power, "nothing is up until firmware enables the LDOs");
    i2c_write(&mut b, 0x34, 0x96, 28);
    i2c_write(&mut b, 0x34, 0x90, 0x1a);                  // BLDO1, ALDO4, ALDO2
    assert!(!b.rails.panel_reset && b.rails.panel_power);
    assert!((b.rails.backlight - 1.0).abs() < 1e-9);
    assert!(b.host_state().contains("\"chip\":\"AXP2101\""));
}

/// The INA3221 sees the cell on channel 1: its bus voltage register follows the power chip's.
#[test]
fn v1_1_s_monitor_follows_the_cell() {
    let mut b = board("core2-v1.1");
    b.advance_to(2 * board_kit::CYCLES_PER_SECOND / 1000);
    let mut d = endpoint(&mut b, 0x40);
    d.start(false); d.write(0x02); d.start(true);
    let raw = (d.read() as u16) << 8 | d.read() as u16;
    d.stop();
    assert!(raw > 0, "channel 1's bus voltage reads the cell");
}

/// GPIO2 reaches the speaker through the NS4168 while the AXP192's GPIO2 leaves its CTRL high (at
/// 3.3 V it plays the right slot); driven low, CTRL shuts it down.
#[test]
fn the_speaker_plays_gpio2_through_the_ns4168_while_the_pmic_enables_it() {
    let mut b = board("core2-v1.3");
    let play = |b: &mut Board| { let mut s = [1000i16, -1000]; b.i2s_output(2, 48_000, 2, &mut s); s };
    i2c_write(&mut b, 0x34, 0x93, 0x00);                  // AXP192 GPIO2: open-drain output
    i2c_write(&mut b, 0x34, 0x94, 0x00);                  // low: CTRL shuts the amplifier down
    assert_eq!(play(&mut b), [0, 0]);
    i2c_write(&mut b, 0x34, 0x94, 0x04);                  // high: the right slot plays
    assert_eq!(play(&mut b), [-1000, 0]);
}

/// GPIO0 is both the NS4168's LRCK and the SPM1423's PDM clock. M5Unified plays on I2S1 and
/// records on I2S0 and leaves it to the sketch to end one before it begins the other (its
/// Microphone example calls `Speaker.end()` before `Mic.begin()`): whichever began last has its
/// clock on GPIO0, and only its part runs.
#[test]
fn gpio0_carries_the_speakers_word_clock_or_the_microphones_pdm_clock() {
    use esp_soc::board::{I2sClockKind::{Bck, Ws}, I2sPins, I2sSide};
    let mut b = board("core2-v1.3");
    i2c_write(&mut b, 0x34, 0x93, 0x00);                  // AXP192 GPIO2: open-drain output, high
    i2c_write(&mut b, 0x34, 0x94, 0x04);
    b.mic_input(16_000, &[3000; 64]);
    let speaker = I2sSide { pdm: false, slave: false, loopback: false, rate: 48_000, bck_hz: 1_536_000 };
    let mic = I2sSide { pdm: true, slave: false, loopback: false, rate: 16_000, bck_hz: 1_024_000 };
    let side = |u: u8, _| if u == 1 { speaker } else { mic };
    // the I2S1 speaker's BCLK on 12, and on GPIO0 its LRCK (I2S1O_WS_OUT, 26) or the I2S0 PDM
    // clock (I2S0I_WS_OUT, 28)
    let sel = |ws: u32| move |p: u8| match p { 0 => ws, 12 => 24, _ => 256 };
    let signals = [(24, 1, true, Bck), (26, 1, true, Ws), (28, 0, false, Ws)];
    let play = |b: &mut Board| { let mut s = [1000i16, -1000]; b.i2s_output(2, 48_000, 2, &mut s); s };

    b.i2s_pins(&I2sPins::of(1, true, 40, sel(26), &signals, side));
    assert_eq!(play(&mut b), [-1000, 0], "the speaker's turn");
    b.i2s_pins(&I2sPins::of(0, false, 40, sel(26), &signals, side));
    let garbled = b.i2s_input(34, 16_000, 1, 4).unwrap();
    b.i2s_pins(&I2sPins::of(0, false, 40, sel(28), &signals, side));
    let heard = b.i2s_input(34, 16_000, 1, 4).unwrap();
    assert!(heard.iter().all(|&v| v > 0), "the microphone's turn: {heard:?}");
    assert!(garbled.iter().any(|&v| v < 0), "on a 48 kHz word clock, out of its range, the microphone's bits do not follow the sound: {garbled:?}");
    b.i2s_pins(&I2sPins::of(1, true, 40, sel(28), &signals, side));
    assert_eq!(play(&mut b), [0, 0], "the amplifier has no word clock");
}
