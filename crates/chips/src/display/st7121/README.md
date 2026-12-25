# ST7121

Sitronix display controller with integrated touch, MIPI-DSI.

## For the model

- A Tab5 panel revision. xiaozhi finds the ST712x touch at I2C 0x55 (16-bit register addresses) and
  reads register 0x0000: 1 means ST7121, 3 means ST7123 ([xiaozhi](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/boards/m5stack/tab5/m5stack_tab5.cc#L183)).
- 1280x720 DSI timing in esp-iot-solution ([header](https://github.com/espressif/esp-iot-solution/blob/11ba5269a35a5a37f1fdb9982352b26091bf7f94/components/display/lcd/esp_lcd_st7121/include/esp_lcd_st7121.h#L92)).
- m5emu: [mod.rs](mod.rs), the panel as a DCS spec; the touch half in
  [../st7123/touch.rs](../st7123/touch.rs) (variant `St7121`).

## Known discrepancies

- 36h's D1 and D0 turn the picture as on the ST7123 (**guess**: esp-iot-solution's driver writes
  them to mirror; no datasheet is at hand).

## Correctness

[Evidence](../../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (other bullets are kept):

- E4: 2 proofs reached it (2 with console checks, 2 with a golden picture) on 1 device, of 2 on devices that carry it ([coverage](../../../../../docs/coverage.json)).
- E3: no unit tests.
- E3 (robustness): `tests/fuzz.rs` sends it any command and data stream without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 1 entry under [Known discrepancies](#known-discrepancies).

## Datasheets

- No datasheet from the maker is linked.

## Reference drivers

- [esp-iot-solution: esp_lcd_st7121](https://github.com/espressif/esp-iot-solution/tree/11ba5269a35a5a37f1fdb9982352b26091bf7f94/components/display/lcd/esp_lcd_st7121)
- [xiaozhi: m5stack_tab5.cc](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/boards/m5stack/tab5/m5stack_tab5.cc)
