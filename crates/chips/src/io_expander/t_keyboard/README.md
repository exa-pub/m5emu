# T-Keyboard (LILYGO T-Deck keyboard)

The T-Deck's keyboard: an ESP32-C3 running LILYGO's `Keyboard_ESP32C3` firmware, scanning a
5 × 7 matrix and answering as an I2C slave at 0x55.

- m5emu: [mod.rs](mod.rs), the firmware's I2C protocol (typed characters, raw mode, the
  keyboard light commands), not a C3.
- Firmware: [Keyboard_ESP32C3.ino](https://github.com/Xinyuan-LilyGO/T-Deck/blob/master/examples/Keyboard_ESP32C3/Keyboard_ESP32C3.ino),
  [T-Keyboard_Keyboard_ESP32C3_250620.bin](https://github.com/Xinyuan-LilyGO/T-Deck/tree/master/firmware)
- Devices: [lilygo/t_deck](../../../../../devices/lilygo/src/t_deck)

## Known discrepancies

The firmware's I2C update commands, scan timing and debounce are not modelled.

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: 2 firmware proofs reached it (1 with console checks, 2 with a golden picture) on 1 device, of 2 on devices that carry it ([coverage](../../../../../docs/coverage.json)): transfers of each proof's run that reached the model, recorded by `scripts/regress.py --coverage`.
- E3: 2 unit tests in this directory; whether their expected values come from the datasheet or from the model is not reviewed yet.
- E3 (robustness): `tests/fuzz.rs` sends it any I2C transaction without a panic.
