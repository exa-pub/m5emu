# SSD1681

Solomon Systech e-paper controller, SPI. Modelled in [mod.rs](mod.rs), with the SSD1680, SSD1683, SSD1677 and the SSD1608 class as variants: both RAMs, window and counters in all eight entry modes, Display Update Control 1 and 2, BUSY, deep sleep, the refresh look. Runs the factory firmware of the Waveshare ESP32-S3-ePaper-1.54 (its xiaozhi build uses SPI3, which the S3 model lacks).

## For the model

- SSD16xx command set: SWRESET 0x12, RAM windows 0x44/0x45, RAM counters 0x4E/0x4F, black RAM 0x24, red RAM 0x26, update control 0x22 then master activation 0x20; BUSY is high while the panel works ([esp-bsp commands](https://github.com/espressif/esp-bsp/blob/850ee485e9b03c32bc2a2bbc433dbfe98c132a6d/components/lcd/esp_lcd_ssd1681/esp_lcd_ssd1681_commands.h#L14), [BUSY wait](https://github.com/espressif/esp-bsp/blob/850ee485e9b03c32bc2a2bbc433dbfe98c132a6d/components/lcd/esp_lcd_ssd1681/esp_lcd_panel_ssd1681.c#L193)).
- 200x200 ([esp-bsp](https://github.com/espressif/esp-bsp/blob/850ee485e9b03c32bc2a2bbc433dbfe98c132a6d/components/lcd/esp_lcd_ssd1681/esp_lcd_panel_ssd1681.c#L27)).
- m5emu: modelled.

## Known discrepancies

Guesses of the model:

- How long BUSY stays high: 2 s for a full refresh (clock enable and display mode 1), 0.6 s for display mode 2 or a bare display stage, 2 ms for SWRESET and sequences without the display stage.
- A full refresh shows the old picture inverted, black, white, then the new one, a quarter of the time each; a partial one changes at its end.
- Driver Output Control's TB reverses the gate scan (needed for the Waveshare 1.54" factory firmware to be upright); GD and SM are not modelled.
- The red RAM is not shown (tri-colour glasses are not modelled); the LUT is not interpreted.

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: 6 firmware proofs reached it (2 with console checks, 6 with a golden picture) on 3 devices, of 6 on devices that carry it ([coverage](../../../../../docs/coverage.json)): transfers of each proof's run that reached the model, recorded by `scripts/regress.py --coverage`.
- E3: 4 unit tests in this directory; whether their expected values come from the datasheet or from the model is not reviewed yet.
- E3 (robustness): `tests/fuzz.rs` sends it any command and data stream without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 4 entries under [Known discrepancies](#known-discrepancies).

## Datasheets

- [1.54inch_e-paper_V2_Datasheet.pdf](https://files.waveshare.com/wiki/common/1.54inch_e-paper_V2_Datasheet.pdf) (files.waveshare.com copy, from the research)
- [SSD1681 specification (Adafruit copy, linked by esp-bsp)](https://cdn-learn.adafruit.com/assets/assets/000/099/573/original/SSD1681.pdf)
- No official datasheet from the maker linked yet (the copies above are mirrors).

## Reference drivers

- [esp-bsp: esp_lcd_ssd1681](https://github.com/espressif/esp-bsp/tree/850ee485e9b03c32bc2a2bbc433dbfe98c132a6d/components/lcd/esp_lcd_ssd1681)
- [ZinggJM/GxEPD2](https://github.com/ZinggJM/GxEPD2) (not checked)

## Devices using it (2 families, 3 variants)

[waveshare/esp32_s3_epaper_1_54](../../../../../devices/waveshare/src/esp32_s3_epaper_1_54), [waveshare/esp32_c6_epaper_1_54](../../../../../devices/waveshare/src/esp32_c6_epaper_1_54)
