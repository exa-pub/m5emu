# ILI9881C

Ilitek display controller, MIPI-DSI.

## For the model

- Vendor registers are paged: `FF 98 81 0N` selects page N ([esp-bsp](https://github.com/espressif/esp-bsp/blob/850ee485e9b03c32bc2a2bbc433dbfe98c132a6d/components/lcd/esp_lcd_ili9881c/esp_lcd_ili9881c.c#L22), [linux](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/gpu/drm/panel/panel-ilitek-ili9881c.c#L71)); lane count via 0xB7 (0x03 two lanes). No frame memory.
- Tab5: the default panel, 720x1280 on 2 lanes at 900 Mbps; firmware picks it when nothing answers at I2C 0x55 and then uses a GT911 ([xiaozhi](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/boards/m5stack/tab5/m5stack_tab5.cc#L515)).
- m5emu: modelled in [mod.rs](mod.rs) as a DCS panel taking the video stream; the page-1 ID registers the driver logs are not answered.

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: 7 firmware proofs reached it (6 with console checks, 7 with a golden picture) on 3 devices, of 7 on devices that carry it ([coverage](../../../../../docs/coverage.json)): transfers of each proof's run that reached the model, recorded by `scripts/regress.py --coverage`.
- E3: no unit tests.
- E3 (robustness): `tests/fuzz.rs` sends it any command and data stream without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.

## Datasheets

- [ILI9881C specification (copy linked by esp-bsp)](https://www.internetsomething.com/lcd/ILI9881C-3lane-mipi-gramless.pdf)
- No official datasheet from the maker linked yet (the copies above are mirrors).

## Reference drivers

- [esp-bsp: esp_lcd_ili9881c](https://github.com/espressif/esp-bsp/tree/850ee485e9b03c32bc2a2bbc433dbfe98c132a6d/components/lcd/esp_lcd_ili9881c)
- [linux: panel-ilitek-ili9881c.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/gpu/drm/panel/panel-ilitek-ili9881c.c)
- [xiaozhi: m5stack_tab5.cc](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/boards/m5stack/tab5/m5stack_tab5.cc)

## Devices using it (2 families, 2 variants)

[m5stack/tab5](../../../../../devices/m5stack/src/tab5), [waveshare/esp32_p4_wifi6_touch_lcd](../../../../../devices/waveshare/src/esp32_p4_wifi6_touch_lcd) (option)
