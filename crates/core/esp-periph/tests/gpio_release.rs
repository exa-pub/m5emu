#[test]
fn released_pad_resolves_output_pulls_and_interrupts() {
    let mut gpio = esp_periph::Gpio::new();
    for pin in [0, 7, 32, 48] {
        let bit = 1u64 << pin;
        gpio.write(0x74 + 4 * pin as u32, (3 << 7) | (1 << 13));
        gpio.set_input(pin as u8, false);
        gpio.set_pulls(pin as u8, true, false);
        assert_eq!(gpio.input & bit, 0);
        assert!(gpio.release_input(pin as u8));
        assert_ne!(gpio.input & bit, 0);
        assert_ne!(gpio.status & bit, 0);
        let (out, ena, shift) = if pin < 32 {
            (4, 0x24, pin)
        } else {
            (0x10, 0x30, pin - 32)
        };
        gpio.write(ena, 1 << shift);
        assert_eq!(gpio.input & bit, 0);
        gpio.write(out, 1 << shift);
        assert_ne!(gpio.input & bit, 0);
        gpio.set_input(pin as u8, false);
        assert!(!gpio.level(pin as u8));
        gpio.release_input(pin as u8);
        assert!(gpio.level(pin as u8));
        gpio.set_pulls(pin as u8, false, true);
        gpio.write(ena + 4, 1 << shift);
        assert!(!gpio.level(pin as u8));
        gpio.set_pulls(pin as u8, false, false);
        assert!(gpio.level(pin as u8));
    }
    let before = gpio.input;
    assert!(!gpio.release_input(255));
    assert!(!gpio.set_input(255, false));
    gpio.set_pulls(255, false, true);
    assert_eq!(gpio.input, before);
}

#[test]
fn output_edges_only_queue_for_selected_matrix_inputs() {
    for select in [0x40, 0x80] {
        let mut gpio = esp_periph::Gpio::new();
        gpio.input_select = select;
        for pin in [4, 40] {
            if select == 0x40 && pin == 40 { continue; }
            let (out, enable) = if pin < 32 { (4, 0x24) } else { (0x10, 0x30) };
            let bit = 1 << (pin % 32);
            gpio.write(enable, bit);
            gpio.write(out, bit);
            assert!(gpio.input_changes.is_empty());
            gpio.write(0x154, select | pin);
            gpio.write(0x158, select | pin); // A second route must survive removal of the first.
            gpio.write(0x154, 0x3c);
            gpio.write(out, 0);
            assert_eq!(gpio.input_changes, [(pin as u8, false)]);
            gpio.input_changes.clear();
            gpio.write(0x158, pin | (select / 2)); // Inversion without matrix selection.
            gpio.write(out, bit);
            assert!(gpio.input_changes.is_empty());
            gpio.write(0x158, select | pin | (select / 2));
            gpio.write(out, 0);
            assert_eq!(gpio.input_changes, [(pin as u8, false)]);
            gpio.input_changes.clear();
            gpio.write(0x158, select | (select / 2 - 1)); // Constant/invalid pin.
            gpio.write(out, bit);
            assert!(gpio.input_changes.is_empty());
        }
    }
}

#[test]
fn input_change_result_does_not_depend_on_irq_configuration() {
    let mut gpio = esp_periph::Gpio::new();
    assert!(gpio.set_input(4, false));
    assert!(!gpio.set_input(4, false));
    assert!(gpio.release_input(4));
    assert!(!gpio.release_input(4));
    assert_eq!(gpio.status, 0);
}

/// An I2C line with its pull-up resistor on the board reads high against the pad's pull-down
/// (M5GFX tells boards apart by such pulls), and low while the SoC drives it low.
#[test]
fn board_pulls_win_over_the_pad_pulls_but_not_over_a_driven_level() {
    let mut gpio = esp_periph::Gpio::new();
    let bit = 1u64 << 8;
    gpio.set_pulls(8, false, true);
    assert_eq!(gpio.input & bit, 0);
    assert!(gpio.set_board_pulls(bit, 0));
    assert!(gpio.level(8));
    gpio.write(0x24, bit as u32);
    assert!(!gpio.level(8), "the SoC's output low wins");
    gpio.write(0x28, bit as u32);
    assert!(gpio.level(8));
    assert!(gpio.set_board_pulls(0, 0));
    gpio.set_pulls(8, true, false);
    assert!(gpio.set_board_pulls(0, bit));
    assert!(!gpio.level(8), "a board pull-down wins over the pad's pull-up");
    assert!(!gpio.level(8));
}

/// LovyanGFX's pinMode(input_pulldown): PAD_DRIVER (open drain) on, the output set high and
/// enabled — released, so the pin reads its pulls (M5GFX reads the Cardputer's G5/G6/G8/G9 so).
#[test]
fn an_open_drain_output_driven_high_is_released() {
    let mut gpio = esp_periph::Gpio::new();
    let bit = 1u32 << 5;
    gpio.set_pulls(5, false, true);
    gpio.write(0x74 + 4 * 5, 1 << 2);
    gpio.write(0x08, bit);
    gpio.write(0x24, bit);
    assert!(!gpio.level(5), "released to the pull-down");
    gpio.write(0x0c, bit);
    assert!(!gpio.level(5));
    gpio.set_pulls(5, true, false);
    assert!(!gpio.level(5), "driven low");
    gpio.write(0x08, bit);
    assert!(gpio.level(5), "released to the pull-up");
    gpio.write(0x74 + 4 * 5, 0);
    gpio.set_pulls(5, false, true);
    assert!(gpio.level(5), "push-pull high");
}
