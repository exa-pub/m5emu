# SSD1677

Solomon Systech e-paper controller, SPI. Modelled as a variant of [../ssd1681/mod.rs](../ssd1681/mod.rs): 800x480, X addresses in pixels as two bytes.

## For the model

- SSD16xx command set: SWRESET 0x12, RAM windows 0x44/0x45, RAM counters 0x4E/0x4F, black RAM 0x24, red RAM 0x26, update control 0x22 then master activation 0x20; BUSY is high while the panel works ([LovyanGFX](https://github.com/lovyan03/LovyanGFX/blob/6b09d5c3bec906ad1b4b736ef5bb0060f097cdf9/src/lgfx/v1/panel/Panel_SSD1677.inl#L46), [xiaozhi 3.97"](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/boards/waveshare/esp32-s3-epaper-3.97/custom_lcd_display.cc#L272)).
- 800x480 with 8 pixels per byte along the source axis; 4-level grey uses both RAMs as bit planes ([LovyanGFX](https://github.com/lovyan03/LovyanGFX/blob/6b09d5c3bec906ad1b4b736ef5bb0060f097cdf9/src/lgfx/v1/panel/Panel_SSD1677.hpp#L30)).
- m5emu: modelled.

## Known discrepancies

Guesses of the model:

- Refresh times and look as for the SSD1681; the 4-level grey of LovyanGFX's two-plane mode is not shown.

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: 4 firmware proofs reached it (2 with console checks, 4 with a golden picture) on 2 devices, of 4 on devices that carry it ([coverage](../../../../../docs/coverage.json)): transfers of each proof's run that reached the model, recorded by `scripts/regress.py --coverage`.
- E3: 4 unit tests of the shared model ([ssd1681](../ssd1681)); none for this variant.
- E3 (robustness): `tests/fuzz.rs` sends the shared model ([ssd1681](../ssd1681)) any command and data stream without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 1 entry under [Known discrepancies](#known-discrepancies).

## Datasheets

- No official datasheet from the maker linked yet.

## Reference drivers

- [M5GFX: Panel_SSD1677.inl](https://github.com/m5stack/M5GFX/blob/504242a08f9f0518455596316cd83e92c66aeb10/src/lgfx/v1/panel/Panel_SSD1677.inl)
- [xiaozhi: esp32-s3-epaper-3.97/custom_lcd_display.cc](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/boards/waveshare/esp32-s3-epaper-3.97/custom_lcd_display.cc)
- [ZinggJM/GxEPD2](https://github.com/ZinggJM/GxEPD2) (not checked)

## Devices using it (2 families, 2 variants)

[waveshare/esp32_s3_epaper_3_97](../../../../../devices/waveshare/src/esp32_s3_epaper_3_97), [seeed/reterminal_sticky](../../../../../devices/seeed/src/reterminal_sticky)
