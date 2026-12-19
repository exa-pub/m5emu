# TCA8418

Texas Instruments I2C keypad scan controller with 18 GPIOs, address 0x34.

- m5emu: [mod.rs](mod.rs): the key event FIFO, INT_STAT, the matrix configuration and INT.
- Datasheet: [TCA8418 (SCPS215)](https://www.ti.com/lit/ds/symlink/tca8418.pdf)
- Drivers: [Adafruit_TCA8418](https://github.com/adafruit/Adafruit_TCA8418),
  [xiaozhi tca8418_keyboard.cc](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/m5stack/cardputer-adv/tca8418_keyboard.cc)
- Devices: the M5Stack Cardputer-Adv ([cardputer](../../../../../devices/m5stack/src/cardputer))

## Correctness

[Evidence](../../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (other bullets are kept):

- E4: 3 proofs reached it (2 with console checks, 3 with a golden picture) on 1 device, of 3 on devices that carry it ([coverage](../../../../../docs/coverage.json)).
- E3: 4 unit tests here; not reviewed whether their expected values come from the datasheet or from the model.
- E3 (robustness): `tests/fuzz.rs` sends it any I2C transaction without a panic.
- E1: 1 guess marked in the code; none listed under Known discrepancies yet.
