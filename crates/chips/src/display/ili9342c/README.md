# ILI9342C

Ilitek display controller, SPI.

## For the model

- MIPI DCS commands: CASET 0x2A, RASET 0x2B, RAMWR 0x2C, MADCTL 0x36, COLMOD 0x3A, RDDID 0x04 ([esp-idf](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/esp_lcd/include/esp_lcd_panel_commands.h#L11)).
- 320x240 frame memory ([LovyanGFX](https://github.com/lovyan03/LovyanGFX/blob/6b09d5c3bec906ad1b4b736ef5bb0060f097cdf9/src/lgfx/v1/panel/Panel_ILI9342.hpp#L32)).
- RDDID values from M5GFX board detection (first byte read in the low byte): low byte 0xE3, read over 3-wire SPI (MOSI as data line). M5GFX checks it for the M5Stack Basic/Fire family ([M5GFX](https://github.com/m5stack/M5GFX/blob/504242a08f9f0518455596316cd83e92c66aeb10/src/board_detect/m5/esp32_d0wdq6.inl#L135)) and on the CoreS3/StackChan ([M5GFX](https://github.com/m5stack/M5GFX/blob/504242a08f9f0518455596316cd83e92c66aeb10/src/board_detect/m5/generated/esp32s3_board_data.hpp#L512)); the Core2 is told apart by its touch chip instead. m5emu: a PanelSpec (Core, Core2).

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: 41 firmware proofs reached it (14 with console checks, 36 with a golden picture) on 14 devices, of 44 on devices that carry it ([coverage](../../../../../docs/coverage.json)): transfers of each proof's run that reached the model, recorded by `scripts/regress.py --coverage`.
- E3: no unit tests.
- E3 (robustness): `tests/fuzz.rs` sends it any command and data stream without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.

## Datasheets

- [Datasheet (M5Stack copy)](https://m5stack.oss-cn-shenzhen.aliyuncs.com/resource/docs/datasheet/core/ILI9342C-ILITEK.pdf)
- No official datasheet from the maker linked yet (the copies above are mirrors).

## Reference drivers

- [M5GFX: Panel_ILI9342.hpp](https://github.com/m5stack/M5GFX/blob/504242a08f9f0518455596316cd83e92c66aeb10/src/lgfx/v1/panel/Panel_ILI9342.hpp)
- [LovyanGFX: Panel_ILI9342.hpp](https://github.com/lovyan03/LovyanGFX/blob/6b09d5c3bec906ad1b4b736ef5bb0060f097cdf9/src/lgfx/v1/panel/Panel_ILI9342.hpp)
- [Arduino_GFX: Arduino_ILI9342.cpp](https://github.com/moononournation/Arduino_GFX/blob/e787ef37cb1549b22b0c96a89e13be27f2fab4ec/src/display/Arduino_ILI9342.cpp)

## Devices using it (5 families, 5 variants)

[espressif/esp32_s3_box](../../../../../devices/espressif/src/esp32_s3_box), [espressif/esp32_s3_box_3](../../../../../devices/espressif/src/esp32_s3_box_3), [m5stack/cores3](../../../../../devices/m5stack/src/cores3), [m5stack/stackchan](../../../../../devices/m5stack/src/stackchan), [m5stack/core2](../../../../../devices/m5stack/src/core2)
