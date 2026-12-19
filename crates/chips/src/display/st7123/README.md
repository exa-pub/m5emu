# ST7123

Sitronix TDDI controller (display and touch), MIPI-DSI.

## For the model

- Touch on I2C 0x55 ([esp-iot-solution](https://github.com/espressif/esp-iot-solution/blob/11ba5269a35a5a37f1fdb9982352b26091bf7f94/components/display/lcd_touch/esp_lcd_touch_st7123/include/esp_lcd_touch_st7123.h#L31)), 16-bit register addresses; register 0x0000 reads 3 on the ST7123, 1 on the ST7121 ([xiaozhi](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/boards/m5stack/tab5/m5stack_tab5.cc#L183)).
- esp-iot-solution ships a 1560x720 timing ([header](https://github.com/espressif/esp-iot-solution/blob/11ba5269a35a5a37f1fdb9982352b26091bf7f94/components/display/lcd/esp_lcd_st7123/include/esp_lcd_st7123.h#L101)); xiaozhi's Tab5 config is 720x1280 for every panel ([config.h](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/boards/m5stack/tab5/config.h#L38)).
- m5emu: [mod.rs](mod.rs), the panel as a DCS spec; the touch half in [touch.rs](touch.rs).

- Touch protocol: §6 of the TDDI interface protocol below (status 0001h, resolution 0005h..0009h, reporting table from 0010h, INT cleared when the last point is read).
- Guesses: the firmware revision bytes (0.0.0.1), a fresh table every 10 ms while touched and one at the lift, a touch's area and intensity (8, 64), ready as soon as reset ends; the panel's RDDID (04h) reads zero.

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: 2 firmware proofs reached it (2 with console checks, 2 with a golden picture) on 1 device, of 2 on devices that carry it ([coverage](../../../../../docs/coverage.json)): transfers of each proof's run that reached the model, recorded by `scripts/regress.py --coverage`.
- E3: 1 unit test in this directory; whether their expected values come from the datasheet or from the model is not reviewed yet.
- E3 (robustness): `tests/fuzz.rs` sends it any I2C transaction without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 1 guess marked in the code; none listed under Known discrepancies yet.

## Datasheets

- [ST7123_SPEC_Preliminary_V0.5.pdf](https://m5stack-doc.oss-cn-shenzhen.aliyuncs.com/1132/ST7123_SPEC_Preliminary_V0.5.pdf) (m5stack-doc.oss-cn-shenzhen.aliyuncs.com copy, from the research)
- [ST7123 TDDI interface protocol V01.11 (Espressif copy)](https://dl.espressif.com/AE/esp-iot-solution/ST7123+TDDI+Interface+Protocol+V01.11.pdf)
- No official datasheet from the maker linked yet (the copies above are mirrors).

## Reference drivers

- [esp-iot-solution: esp_lcd_st7123](https://github.com/espressif/esp-iot-solution/tree/11ba5269a35a5a37f1fdb9982352b26091bf7f94/components/display/lcd/esp_lcd_st7123)
- [esp-iot-solution: esp_lcd_touch_st7123](https://github.com/espressif/esp-iot-solution/tree/11ba5269a35a5a37f1fdb9982352b26091bf7f94/components/display/lcd_touch/esp_lcd_touch_st7123)
- [xiaozhi: m5stack_tab5.cc](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/boards/m5stack/tab5/m5stack_tab5.cc)

## Devices using it (1 families, 1 variants)

[m5stack/tab5](../../../../../devices/m5stack/src/tab5) (option)
