# FT3168

FocalTech touch controller, I2C. Modelled by the [FT6336U model](../ft6336u/mod.rs) with
`Variant::Ft3168` ([mod.rs](mod.rs)). The chip ID (0x03) and two point records are guesses.

## For the model

- I2C 0x38 ([esp-bsp](https://github.com/espressif/esp-bsp/blob/850ee485e9b03c32bc2a2bbc433dbfe98c132a6d/components/lcd_touch/esp_lcd_touch_ft5x06/include/esp_lcd_touch_ft5x06.h#L39))).
- 8-bit registers: point count at 0x02, then 6-byte point records from 0x03 (0x03, 0x09, 0x0F, ...) ([esp-bsp](https://github.com/espressif/esp-bsp/blob/850ee485e9b03c32bc2a2bbc433dbfe98c132a6d/components/lcd_touch/esp_lcd_touch_ft5x06/esp_lcd_touch_ft5x06.c#L24)); chip ID (`CIPHER`) at 0xA3, vendor ID at 0xA8 ([esp-bsp](https://github.com/espressif/esp-bsp/blob/850ee485e9b03c32bc2a2bbc433dbfe98c132a6d/components/lcd_touch/esp_lcd_touch_ft5x06/esp_lcd_touch_ft5x06.c#L69), [SensorLib](https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/touch/TouchDrvFT6X36.hpp#L238)).
- Chip ID value for the FT3168: not found in the drivers checked (unverified).
- xiaozhi drives it with the generic FT5x06 driver at 0x38 ([amoled-1.8 board](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/boards/waveshare/esp32-s3-touch-amoled-1.8/esp32-s3-touch-amoled-1.8.cc#L345)). Conflict: for the 2.06" boards xiaozhi probes an FT6146 (0x38) or a CST820B (0x15), not an FT3168 ([amoled_2_06_touch.h](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/boards/waveshare/amoled_2_06_touch.h#L29)).
- m5emu: modelled as a variant of the FT6336U model.

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: 8 firmware proofs reached it (2 with console checks, 8 with a golden picture) on 4 devices, of 9 on devices that carry it ([coverage](../../../../../docs/coverage.json)): transfers of each proof's run that reached the model, recorded by `scripts/regress.py --coverage`.
- E3: 5 unit tests of the shared model ([ft6336u](../ft6336u)); none for this variant.
- E3 (robustness): `tests/fuzz.rs` sends the shared model ([ft6336u](../ft6336u)) any I2C transaction without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 1 guess marked in the code; none listed under Known discrepancies yet.

## Datasheets

- [FT3168.pdf](https://files.waveshare.com/wiki/common/FT3168.pdf) (files.waveshare.com copy, from the research)
- No official datasheet from the maker linked yet (the copies above are mirrors).

## Reference drivers

- [esp-bsp: esp_lcd_touch_ft5x06](https://github.com/espressif/esp-bsp/tree/850ee485e9b03c32bc2a2bbc433dbfe98c132a6d/components/lcd_touch/esp_lcd_touch_ft5x06)
- [SensorLib: TouchDrvFT6X36.hpp](https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/touch/TouchDrvFT6X36.hpp)

## Devices using it (4 families, 4 variants)

[waveshare/esp32_s3_touch_amoled_1_8](../../../../../devices/waveshare/src/esp32_s3_touch_amoled_1_8), [waveshare/esp32_s3_touch_amoled_2_06](../../../../../devices/waveshare/src/esp32_s3_touch_amoled_2_06), [waveshare/esp32_c6_touch_amoled_1_8](../../../../../devices/waveshare/src/esp32_c6_touch_amoled_1_8), [waveshare/esp32_c6_touch_amoled_2_06](../../../../../devices/waveshare/src/esp32_c6_touch_amoled_2_06)
