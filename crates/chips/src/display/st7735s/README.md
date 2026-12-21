# ST7735S

Sitronix display controller, SPI. The notes also cover the ST7735 and ST7735R, which the same
drivers serve.

## For the model

- MIPI DCS commands: CASET 0x2A, RASET 0x2B, RAMWR 0x2C, MADCTL 0x36, COLMOD 0x3A, RDDID 0x04
  ([esp-idf](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/esp_lcd/include/esp_lcd_panel_commands.h#L11)).
- 132x162 frame memory ([LovyanGFX](https://github.com/lovyan03/LovyanGFX/blob/6b09d5c3bec906ad1b4b736ef5bb0060f097cdf9/src/lgfx/v1/panel/Panel_ST7735.hpp#L32)). StickC: 80x160 ST7735S at offset 26/1, inverted ([M5GFX](https://github.com/m5stack/M5GFX/blob/504242a08f9f0518455596316cd83e92c66aeb10/src/board_detect/m5/generated/esp32_d0wdq6_board_data.hpp#L16)).
- RDDID values from M5GFX board detection (first byte read in the low byte): StickC low byte 0x7C
  ([M5GFX](https://github.com/m5stack/M5GFX/blob/504242a08f9f0518455596316cd83e92c66aeb10/src/board_detect/m5/esp32_d0wdq6.inl#L265)); AtomS3 ST7735S 0x7683 or 0x897C under mask 0xFFFF ([M5GFX](https://github.com/m5stack/M5GFX/blob/504242a08f9f0518455596316cd83e92c66aeb10/src/board_detect/m5/generated/esp32s3_board_data.hpp#L705)). m5emu: a PanelSpec
  (StickC).

## Correctness

[Evidence](../../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (other bullets are kept):

- E4: 21 proofs reached it (14 with console checks, 21 with a golden picture) on 12 devices, of 22 on devices that carry it ([coverage](../../../../../docs/coverage.json)).
- E3: no unit tests.
- E3 (robustness): `tests/fuzz.rs` sends it any command and data stream without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E5 ([driver oracle](../../../../../tests/driver-oracle/README.md), nightly): LovyanGFX with
  M5GFX's board data draws and reads back in eight rotations.

## Datasheets

- [ST7735R datasheet (Adafruit copy)](https://cdn-shop.adafruit.com/datasheets/ST7735R_V0.2.pdf)

## Reference drivers

- [LovyanGFX: Panel_ST7735.hpp](https://github.com/lovyan03/LovyanGFX/blob/6b09d5c3bec906ad1b4b736ef5bb0060f097cdf9/src/lgfx/v1/panel/Panel_ST7735.hpp)
- [linux: st7735r.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/gpu/drm/sitronix/st7735r.c)
- [Arduino_GFX: Arduino_ST7735.cpp](https://github.com/moononournation/Arduino_GFX/blob/e787ef37cb1549b22b0c96a89e13be27f2fab4ec/src/display/Arduino_ST7735.cpp)
