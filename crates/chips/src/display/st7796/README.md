# ST7796

Sitronix display controller, SPI, 8080 or MIPI-DSI. Modelled in [mod.rs](mod.rs) with the shared DCS model ([dcs.rs](../dcs.rs)): 320x480, and the 222x480 glass at column 49.

## For the model

- MIPI DCS commands: CASET 0x2A, RASET 0x2B, RAMWR 0x2C, MADCTL 0x36, COLMOD 0x3A, RDDID 0x04 ([esp-idf](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/esp_lcd/include/esp_lcd_panel_commands.h#L11)).
- 320x480 ([LovyanGFX](https://github.com/lovyan03/LovyanGFX/blob/6b09d5c3bec906ad1b4b736ef5bb0060f097cdf9/src/lgfx/v1/panel/Panel_ST7796.hpp#L32), [Arduino_GFX](https://github.com/moononournation/Arduino_GFX/blob/e787ef37cb1549b22b0c96a89e13be27f2fab4ec/src/display/Arduino_ST7796.h#L6)); interfaces per [esp-bsp](https://github.com/espressif/esp-bsp/blob/850ee485e9b03c32bc2a2bbc433dbfe98c132a6d/components/lcd/esp_lcd_st7796/README.md#L9).
- m5emu: modelled.

## Known discrepancies

Guesses of the model:

- RDDID reads 00h: no source checked states the ST7796's ID.
- The vendor registers (F0h unlock, gamma, power) are kept, not modelled.

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: 18 firmware proofs reached it (9 with console checks, 17 with a golden picture) on 10 devices, of 18 on devices that carry it ([coverage](../../../../../docs/coverage.json)): transfers of each proof's run that reached the model, recorded by `scripts/regress.py --coverage`.
- E3: 2 unit tests in this directory; whether their expected values come from the datasheet or from the model is not reviewed yet.
- E3 (robustness): `tests/fuzz.rs` sends it any command and data stream without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 2 entries under [Known discrepancies](#known-discrepancies).

## Datasheets

- [ST7796S_Datasheet.pdf](https://cdn.static.spotpear.com/uploads/picture/learn/ESP32/ESP32S3-MAX35-Only-Board/ST7796S_Datasheet.pdf) (cdn.static.spotpear.com copy, from the research)
- [ST7796S_Datasheet.pdf](https://files.waveshare.com/wiki/common/ST7796S_Datasheet.pdf) (files.waveshare.com copy, from the research)
- [ST7796S-Sitronix.pdf](https://github.com/Freenove/Freenove_ESP32_S3_Display/blob/main/Datasheet/ST7796S-Sitronix.pdf) (github.com copy, from the research)
- No official datasheet from the maker linked yet (the copies above are mirrors).

## Reference drivers

- [esp-bsp: esp_lcd_st7796](https://github.com/espressif/esp-bsp/tree/850ee485e9b03c32bc2a2bbc433dbfe98c132a6d/components/lcd/esp_lcd_st7796)
- [LovyanGFX: Panel_ST7796.hpp](https://github.com/lovyan03/LovyanGFX/blob/6b09d5c3bec906ad1b4b736ef5bb0060f097cdf9/src/lgfx/v1/panel/Panel_ST7796.hpp)
- [Arduino_GFX: Arduino_ST7796.cpp](https://github.com/moononournation/Arduino_GFX/blob/e787ef37cb1549b22b0c96a89e13be27f2fab4ec/src/display/Arduino_ST7796.cpp)

## Devices using it (8 families, 8 variants)

[lcdwiki/es3c40p](../../../../../devices/lcdwiki/src/es3c40p), [lilygo/t_display_s3_pro_mvsr_lora](../../../../../devices/lilygo/src/t_display_s3_pro_mvsr_lora), [spotpear/tv](../../../../../devices/spotpear/src/tv), [waveshare/esp32_p4_wifi6_touch_lcd_3_5](../../../../../devices/waveshare/src/esp32_p4_wifi6_touch_lcd_3_5), [waveshare/esp32_s3_touch_lcd_3_5](../../../../../devices/waveshare/src/esp32_s3_touch_lcd_3_5), [waveshare/esp32_c5_touch_lcd_3_5](../../../../../devices/waveshare/src/esp32_c5_touch_lcd_3_5), [waveshare/esp32_s3_cam](../../../../../devices/waveshare/src/esp32_s3_cam) (option), [waveshare/esp32_touch_lcd_3_5](../../../../../devices/waveshare/src/esp32_touch_lcd_3_5)
