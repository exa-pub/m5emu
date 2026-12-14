# TCA8418

Texas Instruments I2C keypad scan controller with 18 GPIOs, address 0x34.

- m5emu: [mod.rs](mod.rs): the key event FIFO, INT_STAT, the matrix configuration and INT.
- Datasheet: [TCA8418 (SCPS215)](https://www.ti.com/lit/ds/symlink/tca8418.pdf)
- Drivers: [Adafruit_TCA8418](https://github.com/adafruit/Adafruit_TCA8418),
  [xiaozhi tca8418_keyboard.cc](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/m5stack/cardputer-adv/tca8418_keyboard.cc)
- Devices: the M5Stack Cardputer-Adv ([cardputer](../../../../../devices/m5stack/src/cardputer))
