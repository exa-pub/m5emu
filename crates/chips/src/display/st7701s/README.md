# ST7701S

Sitronix display controller, RGB or MIPI-DSI. Modelled in [mod.rs](mod.rs) with the shared DCS model ([dcs.rs](../dcs.rs)): nine-bit 3-wire commands, Command2 banks, SDIR / MADCTL.ML mirroring, the picture from the SoC's RGB stream (LCD_CAM). The RGB path runs the xiaozhi v2.6.0 firmware of the Waveshare 4B (its 3-wire lines go through a TCA9554, a device matter); the MIPI-DSI variant (`ST7701S_DSI_480X800`, commands as DSI packets) the xiaozhi firmware of the Waveshare ESP32-P4-WIFI6-Touch-LCD-4.3. Its RDDID answer (88h 80h 00h) is a guess: the driver only logs it.

## For the model

- 3-wire SPI for commands plus parallel RGB for pixels, or MIPI-DSI ([esp-iot-solution README](https://github.com/espressif/esp-iot-solution/blob/11ba5269a35a5a37f1fdb9982352b26091bf7f94/components/display/lcd/esp_lcd_st7701/README.md#L30)).
- Command pages selected with `FF 77 01 00 00 BKx` ([driver](https://github.com/espressif/esp-iot-solution/blob/11ba5269a35a5a37f1fdb9982352b26091bf7f94/components/display/lcd/esp_lcd_st7701/priv_include/esp_lcd_st7701_interface.h#L20)).
- m5emu: modelled.

## Known discrepancies

Guesses of the model:

- Inside a Command2 bank every register except FFh is taken as the bank's, shadowing the DCS commands.
- Reads over the 3-wire bus are not modelled.
- The glass is the size of the RGB stream; porches and timing are the SoC's.

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: 5 firmware proofs reached it (3 with console checks, 5 with a golden picture) on 3 devices, of 5 on devices that carry it ([coverage](../../../../../docs/coverage.json)): transfers of each proof's run that reached the model, recorded by `scripts/regress.py --coverage`.
- E3: 1 unit test in this directory; whether their expected values come from the datasheet or from the model is not reviewed yet.
- E3 (robustness): `tests/fuzz.rs` sends it any command and data stream without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 3 entries under [Known discrepancies](#known-discrepancies).

## Datasheets

- [ST7701S spec V1.4 (Espressif copy)](https://dl.espressif.com/AE/esp-iot-solution/ST7701S_SPEC_%20V1.4.pdf)
- No official datasheet from the maker linked yet (the copies above are mirrors).

## Reference drivers

- [esp-iot-solution: esp_lcd_st7701](https://github.com/espressif/esp-iot-solution/tree/11ba5269a35a5a37f1fdb9982352b26091bf7f94/components/display/lcd/esp_lcd_st7701)
- [linux: panel-sitronix-st7701.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/gpu/drm/panel/panel-sitronix-st7701.c)

## Devices using it (3 families, 3 variants)

[waveshare/esp32_s3_touch_lcd_4b](../../../../../devices/waveshare/src/esp32_s3_touch_lcd_4b), [guition/jc4880p443](../../../../../devices/guition/src/jc4880p443), [waveshare/esp32_p4_wifi6_touch_lcd](../../../../../devices/waveshare/src/esp32_p4_wifi6_touch_lcd) (option)
