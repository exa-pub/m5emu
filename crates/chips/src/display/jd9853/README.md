# JD9853

Jadard display controller, SPI.

## For the model

- MIPI DCS commands: CASET 0x2A, RASET 0x2B, RAMWR 0x2C, MADCTL 0x36, COLMOD 0x3A, RDDID 0x04 ([esp-idf](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/esp_lcd/include/esp_lcd_panel_commands.h#L11)).
- 240x240 panel (HSD015BPN2-A0) on the M5 Chain Captain; LovyanGFX drives it as a GC9xxx-style panel with its own init list ([LovyanGFX](https://github.com/lovyan03/LovyanGFX/blob/6b09d5c3bec906ad1b4b736ef5bb0060f097cdf9/src/lgfx/v1/panel/Panel_JD9853.hpp#L22)).
- m5emu: a DCS stub ([mod.rs](mod.rs)).

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: 3 firmware proofs reached it (3 with console checks, 3 with a golden picture) on 3 devices, of 3 on devices that carry it ([coverage](../../../../../docs/coverage.json)): transfers of each proof's run that reached the model, recorded by `scripts/regress.py --coverage`.
- E3: 1 unit test in this directory; whether their expected values come from the datasheet or from the model is not reviewed yet.
- E3 (robustness): `tests/fuzz.rs` sends it any command and data stream without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.

## Datasheets

- No official datasheet from the maker linked yet.

## Reference drivers

- [M5GFX: Panel_JD9853.hpp](https://github.com/m5stack/M5GFX/blob/504242a08f9f0518455596316cd83e92c66aeb10/src/lgfx/v1/panel/Panel_JD9853.hpp)
- [LovyanGFX: Panel_JD9853.hpp](https://github.com/lovyan03/LovyanGFX/blob/6b09d5c3bec906ad1b4b736ef5bb0060f097cdf9/src/lgfx/v1/panel/Panel_JD9853.hpp)

## Devices using it (3 families, 3 variants)

[m5stack/chain_captain](../../../../../devices/m5stack/src/chain_captain), [labplus/ledong_v2](../../../../../devices/labplus/src/ledong_v2), [labplus/mpython_v3](../../../../../devices/labplus/src/mpython_v3)
