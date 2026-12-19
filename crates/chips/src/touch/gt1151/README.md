# GT1151

Goodix touch controller, I2C. Modelled by the [GT911 model](../gt911/mod.rs) with
`Variant::Gt1151` ([mod.rs](mod.rs)); known discrepancies in the [GT911 README](../gt911/README.md#known-discrepancies).

## For the model

- I2C 0x14 ([esp-bsp](https://github.com/espressif/esp-bsp/blob/850ee485e9b03c32bc2a2bbc433dbfe98c132a6d/components/lcd_touch/esp_lcd_touch_gt1151/include/esp_lcd_touch_gt1151.h#L38)).
- GT911-like: product ID at 0x8140, status/points at 0x814E, 8-byte points, up to 10 ([esp-bsp](https://github.com/espressif/esp-bsp/blob/850ee485e9b03c32bc2a2bbc433dbfe98c132a6d/components/lcd_touch/esp_lcd_touch_gt1151/esp_lcd_touch_gt1151.c#L23)). Differs in config: 240 bytes at 0x8050 with a 16-bit checksum ([linux](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/input/touchscreen/goodix.c#L70)).
- m5emu: modelled as a GT911 variant.

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: 3 firmware proofs reached it (3 with console checks, 3 with a golden picture) on 2 devices, of 3 on devices that carry it ([coverage](../../../../../docs/coverage.json)): transfers of each proof's run that reached the model, recorded by `scripts/regress.py --coverage`.
- E3: 6 unit tests of the shared model ([gt911](../gt911)); none for this variant.
- E3 (robustness): `tests/fuzz.rs` sends the shared model ([gt911](../gt911)) any I2C transaction without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.

## Datasheets

- [GT1151 datasheet (datasheetspdf copy, linked by esp-bsp)](https://datasheetspdf.com/pdf-file/954783/GOODIX/GT1151/1)
- No official datasheet from the maker linked yet (the copies above are mirrors).

## Reference drivers

- [esp-bsp: esp_lcd_touch_gt1151](https://github.com/espressif/esp-bsp/tree/850ee485e9b03c32bc2a2bbc433dbfe98c132a6d/components/lcd_touch/esp_lcd_touch_gt1151)
- [linux: goodix.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/input/touchscreen/goodix.c)

## Devices using it (2 families, 2 variants)

[espressif/esp32_s3_lcd_ev_board](../../../../../devices/espressif/src/esp32_s3_lcd_ev_board), [espressif/esp32_s31_korvo_1](../../../../../devices/espressif/src/esp32_s31_korvo_1)
