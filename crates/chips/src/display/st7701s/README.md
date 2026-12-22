# ST7701S

Sitronix display controller, RGB or MIPI-DSI. Modelled in [mod.rs](mod.rs) with the shared DCS model
([dcs.rs](../dcs.rs)): nine-bit 3-wire commands, Command2 banks, SDIR / MADCTL.ML mirroring, the
picture from the SoC's RGB stream (LCD_CAM). The MIPI-DSI variant (`ST7701S_DSI_480X800`) takes
the commands as DSI packets. Its RDDID answer (88h 80h 00h) is a guess: the driver only logs it.

## For the model

- 3-wire SPI for commands plus parallel RGB for pixels, or MIPI-DSI ([esp-iot-solution README](https://github.com/espressif/esp-iot-solution/blob/11ba5269a35a5a37f1fdb9982352b26091bf7f94/components/display/lcd/esp_lcd_st7701/README.md#L30)).
- Command pages selected with `FF 77 01 00 00 BKx` ([driver](https://github.com/espressif/esp-iot-solution/blob/11ba5269a35a5a37f1fdb9982352b26091bf7f94/components/display/lcd/esp_lcd_st7701/priv_include/esp_lcd_st7701_interface.h#L20)).
- m5emu: modelled.

## Known discrepancies

Guesses of the model:

- Inside a Command2 bank every register except FFh is taken as the bank's, shadowing the DCS
  commands.
- Reads over the 3-wire bus are not modelled.
- The glass is the size of the RGB stream; porches and timing are the SoC's.

## Correctness

[Evidence](../../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (other bullets are kept):

- E4: 6 proofs reached it (6 with console checks, 5 with a golden picture) on 3 devices, of 6 on devices that carry it ([coverage](../../../../../docs/coverage.json)).
- E3: 1 unit test here; not reviewed whether their expected values come from the datasheet or from the model.
- E3 (robustness): `tests/fuzz.rs` sends it any command and data stream without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 3 entries under [Known discrepancies](#known-discrepancies).

## Datasheets

- [ST7701S spec V1.4 (Espressif copy)](https://dl.espressif.com/AE/esp-iot-solution/ST7701S_SPEC_%20V1.4.pdf)

## Reference drivers

- [esp-iot-solution: esp_lcd_st7701](https://github.com/espressif/esp-iot-solution/tree/11ba5269a35a5a37f1fdb9982352b26091bf7f94/components/display/lcd/esp_lcd_st7701)
- [linux: panel-sitronix-st7701.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/gpu/drm/panel/panel-sitronix-st7701.c)
