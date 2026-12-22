# ST7789

Sitronix display controller, SPI or 8080. Modelled in [mod.rs](mod.rs) with the shared DCS model
([dcs.rs](../dcs.rs)): RDDID, RAMCTRL endianness, glass windows 240x320, 240x240, 240x280, 240x284,
135x240.

## For the model

- MIPI DCS commands: CASET 0x2A, RASET 0x2B, RAMWR 0x2C, MADCTL 0x36, COLMOD 0x3A, RDDID 0x04
  ([esp-idf](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/esp_lcd/include/esp_lcd_panel_commands.h#L11)).
- 240x320 frame memory ([LovyanGFX](https://github.com/lovyan03/LovyanGFX/blob/6b09d5c3bec906ad1b4b736ef5bb0060f097cdf9/src/lgfx/v1/panel/Panel_ST7789.hpp#L32)); smaller panels sit at an offset, e.g. StickC Plus 135x240 at
  52/40, inverted ([M5GFX](https://github.com/m5stack/M5GFX/blob/504242a08f9f0518455596316cd83e92c66aeb10/src/board_detect/m5/generated/esp32_d0wdq6_board_data.hpp#L47)).
- RDDID values from M5GFX board detection (first byte read in the low byte): ST7789V2 low byte 0x81
  or 0x85, compared under mask 0xFB ([M5GFX](https://github.com/m5stack/M5GFX/blob/504242a08f9f0518455596316cd83e92c66aeb10/src/board_detect/m5/esp32_d0wdq6.inl#L266)). m5emu: a PanelSpec (ST7789V2 135x240).

## Known discrepancies

Guesses of the model:

- Glass offsets of boards not listed are left to the devices; whether a glass is BGR or IPS is per
  module (the spec defaults: RGB, IPS).

## Correctness

[Evidence](../../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (other bullets are kept):

- E4: 110 proofs reached it (102 with console checks, 108 with a golden picture) on 63 devices, of 128 on devices that carry it ([coverage](../../../../../docs/coverage.json)).
- E3: 2 unit tests here; not reviewed whether their expected values come from the datasheet or from the model.
- E3 (robustness): `tests/fuzz.rs` sends it any command and data stream without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 1 entry under [Known discrepancies](#known-discrepancies).
- E5 ([driver oracle](../../../../../tests/driver-oracle/README.md), nightly): LovyanGFX with
  M5GFX's board data draws and reads back in eight rotations; esp_lcd draws in eight orientations.

## Datasheets

- [ST7789V datasheet v1.3, copy hosted by Espressif](https://dl.espressif.com/dl/schematics/LCD_ST7789.pdf)
- [ST7789V3 datasheet (Waveshare copy)](https://files.waveshare.com/wiki/common/ST7789V3_V0.1.pdf)

## Reference drivers

- [esp-idf: esp_lcd_panel_st7789.c](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/esp_lcd/src/esp_lcd_panel_st7789.c)
- [LovyanGFX: Panel_ST7789.hpp](https://github.com/lovyan03/LovyanGFX/blob/6b09d5c3bec906ad1b4b736ef5bb0060f097cdf9/src/lgfx/v1/panel/Panel_ST7789.hpp)
- [linux: panel-sitronix-st7789v.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/gpu/drm/panel/panel-sitronix-st7789v.c)
