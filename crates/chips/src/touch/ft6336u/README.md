# FT6336

FocalTech touch controller, I2C. Modelled in [mod.rs](mod.rs), which also serves the FT6206,
FT6236, FT5336/FT5x06, FT3267, FT3068, FT3168 and FT6146 as a `Variant`.

## For the model

- I2C 0x38 ([esp-bsp](https://github.com/espressif/esp-bsp/blob/850ee485e9b03c32bc2a2bbc433dbfe98c132a6d/components/lcd_touch/esp_lcd_touch_ft5x06/include/esp_lcd_touch_ft5x06.h#L39))).
- 8-bit registers: point count at 0x02, then 6-byte point records from 0x03 (0x03, 0x09, 0x0F, ...) ([esp-bsp](https://github.com/espressif/esp-bsp/blob/850ee485e9b03c32bc2a2bbc433dbfe98c132a6d/components/lcd_touch/esp_lcd_touch_ft5x06/esp_lcd_touch_ft5x06.c#L24)); chip ID (`CIPHER`) at 0xA3, vendor ID at 0xA8 ([esp-bsp](https://github.com/espressif/esp-bsp/blob/850ee485e9b03c32bc2a2bbc433dbfe98c132a6d/components/lcd_touch/esp_lcd_touch_ft5x06/esp_lcd_touch_ft5x06.c#L69), [SensorLib](https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/touch/TouchDrvFT6X36.hpp#L238)).
- FT6336U chip ID 0x64, vendor ID 0x11 ([SensorLib](https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/touch/TouchDrvFT6X36.hpp#L219)). esp-iot-solution also knows an alternate module address 0x48 ([header](https://github.com/espressif/esp-iot-solution/blob/11ba5269a35a5a37f1fdb9982352b26091bf7f94/components/display/lcd_touch/esp_lcd_touch_ft6336u/include/esp_lcd_touch_ft6336u.h#L28)).
- M5GFX tells the Core2 apart by probing 0x38 and waits 300 ms after power-up for it ([M5GFX](https://github.com/m5stack/M5GFX/blob/504242a08f9f0518455596316cd83e92c66aeb10/src/board_detect/m5/esp32_d0wdq6.inl#L128)).
- m5emu models the FT6336U (Core2); the model also stands for the FT5x06/FT6x36 family (`Variant`).

## Known discrepancies

- Other variants than the FT6336U get the FT6336U's register defaults. The FT3168 and FT6146
  chip IDs (0x03, 0x46) and their two point records are guesses; the FT5x06 variant reads
  chip ID 0x14 (the FT5336's).
- The gesture register (0x01) reads 0.
- FocalTech touch controllers (FT6336U, FT3168, FT5x06 …): after a lift-up the INT line rises once
  the host has read the report or found TD_STATUS empty (a guess).

## Correctness

[Evidence](../../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (other bullets are kept):

- E4: 30 proofs reached it (17 with console checks, 25 with a golden picture) on 14 devices, of 35 on devices that carry it ([coverage](../../../../../docs/coverage.json)).
- E3: 5 unit tests here; not reviewed whether their expected values come from the datasheet or from the model.
- E3 (robustness): `tests/fuzz.rs` sends it any I2C transaction without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 3 entries under [Known discrepancies](#known-discrepancies).

## Datasheets

- [FT6336U application note (register map, Core Electronics copy)](https://core-electronics.com.au/attachments/localcontent/FT6336UAppNote_192908d4091.pdf)
- No official datasheet from the maker linked yet (the copies above are mirrors).

## Reference drivers

- [esp-bsp: esp_lcd_touch_ft5x06](https://github.com/espressif/esp-bsp/tree/850ee485e9b03c32bc2a2bbc433dbfe98c132a6d/components/lcd_touch/esp_lcd_touch_ft5x06)
- [SensorLib: TouchDrvFT6X36.cpp](https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/touch/TouchDrvFT6X36.cpp)
- [esp-iot-solution: esp_lcd_touch_ft6336u](https://github.com/espressif/esp-iot-solution/tree/11ba5269a35a5a37f1fdb9982352b26091bf7f94/components/display/lcd_touch/esp_lcd_touch_ft6336u)

## Devices using it (12 families, 12 variants)

[m5stack/cores3](../../../../../devices/m5stack/src/cores3), [m5stack/stackchan](../../../../../devices/m5stack/src/stackchan), [m5stack/core2](../../../../../devices/m5stack/src/core2), [chd/esp32_s3_box](../../../../../devices/chd/src/esp32_s3_box), [lcdwiki/es3c28p](../../../../../devices/lcdwiki/src/es3c28p), [lcdwiki/es3c40p](../../../../../devices/lcdwiki/src/es3c40p), [lckfb/szpi_esp32_s3](../../../../../devices/lckfb/src/szpi_esp32_s3), [waveshare/esp32_p4_wifi6_touch_lcd_3_5](../../../../../devices/waveshare/src/esp32_p4_wifi6_touch_lcd_3_5), [waveshare/esp32_s3_touch_lcd_3_5](../../../../../devices/waveshare/src/esp32_s3_touch_lcd_3_5), [lckfb/szpi_esp32_c3](../../../../../devices/lckfb/src/szpi_esp32_c3), [waveshare/esp32_c5_touch_lcd_3_5](../../../../../devices/waveshare/src/esp32_c5_touch_lcd_3_5), [waveshare/esp32_touch_lcd_3_5](../../../../../devices/waveshare/src/esp32_touch_lcd_3_5)
