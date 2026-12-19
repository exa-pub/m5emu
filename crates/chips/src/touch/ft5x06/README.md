# FT5x06

FocalTech touch controller, I2C. Modelled by the [FT6336U model](../ft6336u/mod.rs) with
`Variant::Ft5x06` ([mod.rs](mod.rs)).

## For the model

- I2C 0x38 ([esp-bsp](https://github.com/espressif/esp-bsp/blob/850ee485e9b03c32bc2a2bbc433dbfe98c132a6d/components/lcd_touch/esp_lcd_touch_ft5x06/include/esp_lcd_touch_ft5x06.h#L39))).
- 8-bit registers: point count at 0x02, then 6-byte point records from 0x03 (0x03, 0x09, 0x0F, ...) ([esp-bsp](https://github.com/espressif/esp-bsp/blob/850ee485e9b03c32bc2a2bbc433dbfe98c132a6d/components/lcd_touch/esp_lcd_touch_ft5x06/esp_lcd_touch_ft5x06.c#L24)); chip ID (`CIPHER`) at 0xA3, vendor ID at 0xA8 ([esp-bsp](https://github.com/espressif/esp-bsp/blob/850ee485e9b03c32bc2a2bbc433dbfe98c132a6d/components/lcd_touch/esp_lcd_touch_ft5x06/esp_lcd_touch_ft5x06.c#L69), [SensorLib](https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/touch/TouchDrvFT6X36.hpp#L238)).
- Chip ID values SensorLib accepts at 0xA3: FT5336 0x14, FT6206 0x06, FT6236 0x36, FT6336U 0x64, FT3267 0x33; vendor ID 0x11 ([SensorLib](https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/touch/TouchDrvFT6X36.hpp#L210)).
- m5emu: modelled as a variant of the FT6336U model.

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: 5 firmware proofs reached it (2 with console checks, 5 with a golden picture) on 4 devices, of 7 on devices that carry it ([coverage](../../../../../docs/coverage.json)): transfers of each proof's run that reached the model, recorded by `scripts/regress.py --coverage`.
- E3: 5 unit tests of the shared model ([ft6336u](../ft6336u)); none for this variant.
- E3 (robustness): `tests/fuzz.rs` sends the shared model ([ft6336u](../ft6336u)) any I2C transaction without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.

## Datasheets

- [FT5x06 datasheet (displayfuture copy, linked by esp-bsp)](https://www.displayfuture.com/Display/datasheet/controller/FT5x06.pdf)
- No official datasheet from the maker linked yet (the copies above are mirrors).

## Reference drivers

- [esp-bsp: esp_lcd_touch_ft5x06](https://github.com/espressif/esp-bsp/tree/850ee485e9b03c32bc2a2bbc433dbfe98c132a6d/components/lcd_touch/esp_lcd_touch_ft5x06)
- [linux: edt-ft5x06.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/input/touchscreen/edt-ft5x06.c)
- [LovyanGFX: Touch_FT5x06.inl](https://github.com/lovyan03/LovyanGFX/blob/6b09d5c3bec906ad1b4b736ef5bb0060f097cdf9/src/lgfx/v1/touch/Touch_FT5x06.inl)

## Devices using it (4 families, 4 variants)

[espressif/esp32_s3_lcd_ev_board](../../../../../devices/espressif/src/esp32_s3_lcd_ev_board), [chd/esp32_s3_box](../../../../../devices/chd/src/esp32_s3_box) (option), [lckfb/szpi_esp32_s3](../../../../../devices/lckfb/src/szpi_esp32_s3) (option), [waveshare/esp32_c6_touch_amoled_1_8](../../../../../devices/waveshare/src/esp32_c6_touch_amoled_1_8) (option)
