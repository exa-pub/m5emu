# ST7262

Sitronix RGB panel driver.

## For the model

- No command interface used by the boards' firmware: the ESP32-S3 streams pixels from PSRAM through the generic RGB panel driver ([esp-idf](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/esp_lcd/rgb/esp_lcd_panel_rgb.c)). (Absence of a register interface unverified.)
- m5emu: modelled in [mod.rs](mod.rs): no commands, the RGB stream shown from power-on.

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: 7 firmware proofs reached it (5 with console checks, 7 with a golden picture) on 4 devices, of 7 on devices that carry it ([coverage](../../../../../docs/coverage.json)): transfers of each proof's run that reached the model, recorded by `scripts/regress.py --coverage`.
- E3: 1 unit test in this directory; whether their expected values come from the datasheet or from the model is not reviewed yet.
- E3 (robustness): `tests/fuzz.rs` sends it any command and data stream without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 1 guess marked in the code; none listed under Known discrepancies yet.

## Datasheets

- [ST7262E43_V0.1_201905.pdf](https://dl.espressif.com/dl/schematics/ST7262E43_V0.1_201905.pdf) (dl.espressif.com copy, from the research)
- [ST7262.pdf](https://files.waveshare.com/wiki/common/ST7262.pdf) (files.waveshare.com copy, from the research)
- No official datasheet from the maker linked yet (the copies above are mirrors).

## Reference drivers

- [esp-idf: esp_lcd_panel_rgb.c](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/esp_lcd/rgb/esp_lcd_panel_rgb.c)

## Devices using it (4 families, 4 variants)

[espressif/esp32_s3_lcd_ev_board](../../../../../devices/espressif/src/esp32_s3_lcd_ev_board), [espressif/esp32_s31_korvo_1](../../../../../devices/espressif/src/esp32_s31_korvo_1), [waveshare/esp32_s3_touch_lcd_4_3c](../../../../../devices/waveshare/src/esp32_s3_touch_lcd_4_3c), [waveshare/esp32_s3_touch_lcd_7c](../../../../../devices/waveshare/src/esp32_s3_touch_lcd_7c)
