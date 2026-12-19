# Waveshare DSI display MCU

The microcontroller on Waveshare's MIPI-DSI display boards (10.1-DSI-TOUCH-A and others) at I2C
0x45, after the Raspberry Pi touchscreen's ATtiny. The part is not named. Stub in [mod.rs](mod.rs):
registers read back as written; 0x96 is the backlight's brightness.

## For the model

- Brightness: register 0x96, one byte ([xiaozhi `esp32-p4-nano`](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/waveshare/esp32-p4-nano)).
- The register range 0x80..0x9F of the Raspberry Pi panel's ATtiny it follows ([Linux rpi-panel-attiny-regulator.c](https://github.com/torvalds/linux/blob/master/drivers/regulator/rpi-panel-attiny-regulator.c)).

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: 1 firmware proof reached it (1 with console checks, 1 with a golden picture) on 1 device, of 1 on devices that carry it ([coverage](../../../../../docs/coverage.json)): transfers of each proof's run that reached the model, recorded by `scripts/regress.py --coverage`.
- E3: 1 unit test in this directory; whether their expected values come from the datasheet or from the model is not reviewed yet.
- E3 (robustness): `tests/fuzz.rs` sends it any I2C transaction without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 1 guess marked in the code; none listed under Known discrepancies yet.
- The model is a stub: it answers enough for firmware to go on, nothing more.
