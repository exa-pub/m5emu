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
