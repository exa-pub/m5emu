# TCA8418

Texas Instruments I2C keypad scan controller with 18 GPIOs, address 0x34.

- m5emu: [mod.rs](mod.rs): the key event FIFO, INT_STAT, the matrix configuration and INT.
- Datasheet: [TCA8418 (SCPS215)](https://www.ti.com/lit/ds/symlink/tca8418.pdf)
- Drivers: [Adafruit_TCA8418](https://github.com/adafruit/Adafruit_TCA8418),
  [xiaozhi tca8418_keyboard.cc](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/m5stack/cardputer-adv/tca8418_keyboard.cc)
- Devices: the M5Stack Cardputer-Adv ([cardputer](../../../../../devices/m5stack/src/cardputer))

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), baseline of the phase-1 audit (2026-12-19):

- E4: 3 firmware proofs (2 with console checks, 3 with a golden picture) on 1 device that carry it ([catalog](../../../../../docs/catalog.md#chips)). Not instrumented: a proof may never address the chip, and goldens were recorded from the emulator.
- E3: 4 unit tests in this directory; whether their expected values come from the datasheet or from the model is not reviewed yet.
- E1: 1 guess marked in the code; none listed under Known discrepancies yet.
