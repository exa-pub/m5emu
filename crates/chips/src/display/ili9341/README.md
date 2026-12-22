# ILI9341

Ilitek display controller, SPI. Modelled in [mod.rs](mod.rs) with the shared DCS model
([dcs.rs](../dcs.rs)): RDID4 009341h, RDDID 00h, BGR glass, an IPS variant (ILI9341V).

## For the model

- MIPI DCS commands: CASET 0x2A, RASET 0x2B, RAMWR 0x2C, MADCTL 0x36, COLMOD 0x3A, RDDID 0x04
  ([esp-idf](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/esp_lcd/include/esp_lcd_panel_commands.h#L11)).
- 240x320 frame memory ([LovyanGFX](https://github.com/lovyan03/LovyanGFX/blob/6b09d5c3bec906ad1b4b736ef5bb0060f097cdf9/src/lgfx/v1/panel/Panel_ILI9341.hpp#L32)). Extra ID registers 0xDA-0xDD ([Arduino_GFX](https://github.com/moononournation/Arduino_GFX/blob/e787ef37cb1549b22b0c96a89e13be27f2fab4ec/src/display/Arduino_ILI9341.h#L65)).
- m5emu: modelled.

## Known discrepancies

Guesses of the model:

- RDDID is the module's: 00h, as LovyanGFX's autodetect expects.
- The glass being BGR is a guess per module.

## Correctness

[Evidence](../../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (other bullets are kept):

- E4: 6 proofs reached it (6 with console checks, 6 with a golden picture) on 4 devices, of 6 on devices that carry it ([coverage](../../../../../docs/coverage.json)).
- E3: 2 unit tests here; not reviewed whether their expected values come from the datasheet or from the model.
- E3 (robustness): `tests/fuzz.rs` sends it any command and data stream without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 2 entries under [Known discrepancies](#known-discrepancies).
- E5 ([driver oracle](../../../../../tests/driver-oracle/README.md), nightly): LovyanGFX with
  M5GFX's board data draws and reads back in eight rotations; esp_lcd draws in eight orientations.

## Datasheets

- [Datasheet (Adafruit copy)](https://cdn-shop.adafruit.com/datasheets/ILI9341.pdf)

## Reference drivers

- [esp-bsp: esp_lcd_ili9341](https://github.com/espressif/esp-bsp/tree/850ee485e9b03c32bc2a2bbc433dbfe98c132a6d/components/lcd/esp_lcd_ili9341)
- [LovyanGFX: Panel_ILI9341.hpp](https://github.com/lovyan03/LovyanGFX/blob/6b09d5c3bec906ad1b4b736ef5bb0060f097cdf9/src/lgfx/v1/panel/Panel_ILI9341.hpp)
- [linux: ili9341.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/gpu/drm/tiny/ili9341.c)
