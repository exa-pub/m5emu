# ST7703

Sitronix display controller, MIPI-DSI.

## For the model

- Vendor commands are unlocked with SETEXTC `B9 F1 12 83` ([esp-iot-solution](https://github.com/espressif/esp-iot-solution/blob/11ba5269a35a5a37f1fdb9982352b26091bf7f94/components/display/lcd/esp_lcd_st7703/esp_lcd_st7703.c#L137), [linux](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/gpu/drm/panel/panel-sitronix-st7703.c#L39)); 720x1280 DPI timing in esp-iot-solution.
- m5emu: `dcs::Panel` with `Interface::Dsi` (mod.rs, 720x720 for Waveshare's 4" panels): DCS packets from the DSI host, the picture from its video stream.

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: 4 firmware proofs reached it (4 with console checks, 4 with a golden picture) on 2 devices, of 4 on devices that carry it ([coverage](../../../../../docs/coverage.json)): transfers of each proof's run that reached the model, recorded by `scripts/regress.py --coverage`.
- E3: no unit tests.
- E3 (robustness): `tests/fuzz.rs` sends it any command and data stream without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.

## Datasheets

- [ST7703 datasheet (Espressif copy)](https://dl.espressif.com/AE/esp-iot-solution/ST7703DA-H3_DS_V0.01_20200819.pdf)
- No official datasheet from the maker linked yet (the copies above are mirrors).

## Reference drivers

- [esp-iot-solution: esp_lcd_st7703](https://github.com/espressif/esp-iot-solution/tree/11ba5269a35a5a37f1fdb9982352b26091bf7f94/components/display/lcd/esp_lcd_st7703)
- [linux: panel-sitronix-st7703.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/gpu/drm/panel/panel-sitronix-st7703.c)

## Devices using it (2 families, 2 variants)

[waveshare/esp32_p4_86_panel](../../../../../devices/waveshare/src/esp32_p4_86_panel), [waveshare/esp32_p4_wifi6_touch_lcd](../../../../../devices/waveshare/src/esp32_p4_wifi6_touch_lcd)
