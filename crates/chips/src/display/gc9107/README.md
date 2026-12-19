# GC9107

GalaxyCore display controller, SPI. Modelled in [mod.rs](mod.rs) with the shared DCS model ([dcs.rs](../dcs.rs)): RDDID 079100h, 128x160 RAM, the AtomS3's 128x128 glass at row 32.

## For the model

- MIPI DCS commands: CASET 0x2A, RASET 0x2B, RAMWR 0x2C, MADCTL 0x36, COLMOD 0x3A, RDDID 0x04 ([esp-idf](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/esp_lcd/include/esp_lcd_panel_commands.h#L11)).
- Frame memory 128x160; the AtomS3's 128x128 panel sits at row offset 32 ([M5GFX](https://github.com/m5stack/M5GFX/blob/504242a08f9f0518455596316cd83e92c66aeb10/src/board_detect/m5/generated/esp32s3_board_data.hpp#L693)). Arduino_GFX defaults to 128x128 with offsets 2/1 ([Arduino_GFX](https://github.com/moononournation/Arduino_GFX/blob/e787ef37cb1549b22b0c96a89e13be27f2fab4ec/src/display/Arduino_GC9107.h#L187)).
- RDDID values from M5GFX board detection (first byte read in the low byte): 0x079100 under mask 0xFFFFFF ([M5GFX](https://github.com/m5stack/M5GFX/blob/504242a08f9f0518455596316cd83e92c66aeb10/src/board_detect/m5/generated/esp32s3_board_data.hpp#L711)); some AtomS3R batches answer only at a slow SPI clock ([M5GFX](https://github.com/m5stack/M5GFX/blob/504242a08f9f0518455596316cd83e92c66aeb10/src/board_detect/prepare.inl#L599)).
- m5emu: modelled.

## Known discrepancies

Guesses of the model:

- The vendor registers are kept, not modelled.

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: 7 firmware proofs reached it (2 with console checks, 7 with a golden picture) on 4 devices, of 15 on devices that carry it ([coverage](../../../../../docs/coverage.json)): transfers of each proof's run that reached the model, recorded by `scripts/regress.py --coverage`.
- E3: 1 unit test in this directory; whether their expected values come from the datasheet or from the model is not reviewed yet.
- E3 (robustness): `tests/fuzz.rs` sends it any command and data stream without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 1 entry under [Known discrepancies](#known-discrepancies).

## Datasheets

- [GC9107 datasheet V1.2 (Espressif copy)](https://dl.espressif.com/AE/esp-iot-solution/GC9107_DataSheet_V1.2.pdf)
- No official datasheet from the maker linked yet (the copies above are mirrors).

## Reference drivers

- [esp-iot-solution: esp_lcd_gc9107](https://github.com/espressif/esp-iot-solution/tree/11ba5269a35a5a37f1fdb9982352b26091bf7f94/components/display/lcd/esp_lcd_gc9107)
- [LovyanGFX: Panel_GC9A01.hpp (Panel_GC9107)](https://github.com/lovyan03/LovyanGFX/blob/6b09d5c3bec906ad1b4b736ef5bb0060f097cdf9/src/lgfx/v1/panel/Panel_GC9A01.hpp#L251)
- [Arduino_GFX: Arduino_GC9107.cpp](https://github.com/moononournation/Arduino_GFX/blob/e787ef37cb1549b22b0c96a89e13be27f2fab4ec/src/display/Arduino_GC9107.cpp)

## Devices using it (6 families, 6 variants)

[m5stack/atoms3_echo_base](../../../../../devices/m5stack/src/atoms3_echo_base), [m5stack/atoms3r_echo_base](../../../../../devices/m5stack/src/atoms3r_echo_base) (option), [m5stack/atoms3r_echo_pyramid](../../../../../devices/m5stack/src/atoms3r_echo_pyramid) (option), [magiclick/magiclick_2p5](../../../../../devices/magiclick/src/magiclick_2p5), [waveshare/esp32_s3_lcd_0_85](../../../../../devices/waveshare/src/esp32_s3_lcd_0_85), [magiclick/magiclick_c3](../../../../../devices/magiclick/src/magiclick_c3)
