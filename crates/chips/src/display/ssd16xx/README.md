# SSD16xx (exact IC unverified)

Solomon Systech e-paper controller, SPI (exact part unverified). Modelled as the `SSD16xx-128x296` variant of [../ssd1681/mod.rs](../ssd1681/mod.rs): the older SSD1608-class commands (0Ch, 3Ah, 3Bh, LUT 32h) are taken and kept.

## For the model

- The maza-ai boards drive a 128x296 panel ([config.h](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/boards/maza-ai/esp32-s3/config.h#L41)) with xiaozhi's shared EPD driver: SSD16xx window/RAM commands plus dummy-line 0x3A, gate time 0x3B and soft start 0x0C, which suggests an older SSD1608/IL3820-class part ([epd_display.cc](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/display/epd_display/epd_display.cc#L257)). The exact IC stays unverified.
- m5emu: modelled.

## Known discrepancies

Guesses of the model:

- Which IC this is stays unverified; the model is the SSD16xx command set.
- Refresh times and look as for the SSD1681.

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: 2 firmware proofs reached it (2 with console checks, 2 with a golden picture) on 2 devices, of 2 on devices that carry it ([coverage](../../../../../docs/coverage.json)): transfers of each proof's run that reached the model, recorded by `scripts/regress.py --coverage`.
- E3: 4 unit tests of the shared model ([ssd1681](../ssd1681)); none for this variant.
- E3 (robustness): `tests/fuzz.rs` sends the shared model ([ssd1681](../ssd1681)) any command and data stream without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 2 entries under [Known discrepancies](#known-discrepancies).

## Datasheets

- No official datasheet from the maker linked yet.

## Reference drivers

- [xiaozhi: display/epd_display/epd_display.cc](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/display/epd_display/epd_display.cc)
- [ZinggJM/GxEPD2](https://github.com/ZinggJM/GxEPD2) (not checked)

## Devices using it (2 families, 2 variants)

[maza_ai/esp32_s3](../../../../../devices/maza_ai/src/esp32_s3), [maza_ai/esp32_s31](../../../../../devices/maza_ai/src/esp32_s31)
