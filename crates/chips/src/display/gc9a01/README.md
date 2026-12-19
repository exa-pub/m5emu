# GC9A01

GalaxyCore display controller, SPI. Modelled in [mod.rs](mod.rs) with the shared DCS model ([dcs.rs](../dcs.rs)): RDDID 019A00h, 240x240 IPS; the round mask is drawn by the page (`screen_shape = "round"`).

## For the model

- MIPI DCS commands: CASET 0x2A, RASET 0x2B, RAMWR 0x2C, MADCTL 0x36, COLMOD 0x3A, RDDID 0x04 ([esp-idf](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/esp_lcd/include/esp_lcd_panel_commands.h#L11)).
- 240x240 round panels ([LovyanGFX](https://github.com/lovyan03/LovyanGFX/blob/6b09d5c3bec906ad1b4b736ef5bb0060f097cdf9/src/lgfx/v1/panel/Panel_GC9A01.hpp#L78)); the M5Dial runs it inverted ([M5GFX](https://github.com/m5stack/M5GFX/blob/504242a08f9f0518455596316cd83e92c66aeb10/src/board_detect/m5/generated/esp32s3_board_data.hpp#L780)).
- RDDID values from M5GFX board detection (first byte read in the low byte): 0x019A00 under mask 0xFFFFFF on the M5Dial ([M5GFX](https://github.com/m5stack/M5GFX/blob/504242a08f9f0518455596316cd83e92c66aeb10/src/board_detect/m5/generated/esp32s3_board_data.hpp#L792)).
- m5emu: modelled.

## Known discrepancies

Guesses of the model:

- The vendor registers behind FEh / EFh are kept, not modelled.

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: 11 firmware proofs reached it (7 with console checks, 11 with a golden picture) on 8 devices, of 11 on devices that carry it ([coverage](../../../../../docs/coverage.json)): transfers of each proof's run that reached the model, recorded by `scripts/regress.py --coverage`.
- E3: 1 unit test in this directory; whether their expected values come from the datasheet or from the model is not reviewed yet.
- E3 (robustness): `tests/fuzz.rs` sends it any command and data stream without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 1 entry under [Known discrepancies](#known-discrepancies).

## Datasheets

- [GC9A01A datasheet (BuyDisplay copy)](https://www.buydisplay.com/download/ic/GC9A01A.pdf)
- No official datasheet from the maker linked yet (the copies above are mirrors).

## Reference drivers

- [esp-bsp: esp_lcd_gc9a01](https://github.com/espressif/esp-bsp/tree/850ee485e9b03c32bc2a2bbc433dbfe98c132a6d/components/lcd/esp_lcd_gc9a01)
- [LovyanGFX: Panel_GC9A01.hpp](https://github.com/lovyan03/LovyanGFX/blob/6b09d5c3bec906ad1b4b736ef5bb0060f097cdf9/src/lgfx/v1/panel/Panel_GC9A01.hpp)
- [Arduino_GFX: Arduino_GC9A01.cpp](https://github.com/moononournation/Arduino_GFX/blob/e787ef37cb1549b22b0c96a89e13be27f2fab4ec/src/display/Arduino_GC9A01.cpp)

## Devices using it (7 families, 7 variants)

[movecall/cuican](../../../../../devices/movecall/src/cuican), [movecall/moji](../../../../../devices/movecall/src/moji), [spotpear/ball](../../../../../devices/spotpear/src/ball), [spotpear/esp32_s3_ai_driver_board](../../../../../devices/spotpear/src/esp32_s3_ai_driver_board), [diy/electronbot](../../../../../devices/diy/src/electronbot), [magiclick/magiclick_c3](../../../../../devices/magiclick/src/magiclick_c3) (option), [wk/esp32_s3_dev](../../../../../devices/wk/src/esp32_s3_dev) (option)
