# SSD1306

Solomon Systech OLED controller, I2C or SPI. Modelled in [mod.rs](mod.rs), with the SH1106 as a variant: I2C control bytes, 4-line SPI, the three addressing modes, start line, offset, multiplex, remaps, inversion, entire-display-on, charge pump, status read. Runs the xiaozhi v2.6.0 firmware of the bread-compact ESP32 (128x32).

## For the model

- 128x64, page-addressed GDDRAM ([linux](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/gpu/drm/solomon/ssd130x.c#L205)); horizontal addressing mode via 0x20 0x00 in esp-idf ([esp-idf](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/esp_lcd/src/esp_lcd_panel_ssd1306.c#L163)).
- I2C 0x3C ([LovyanGFX](https://github.com/lovyan03/LovyanGFX/blob/6b09d5c3bec906ad1b4b736ef5bb0060f097cdf9/src/lgfx/v1/platforms/esp32/Bus_I2C.hpp#L39), [xiaozhi](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/boards/bread-compact-wifi/compact_wifi_board.cc#L54)); 0x3D with SA0 high is from the datasheet (not seen in code). Control byte 0x00 = command stream, 0x40 = data; Linux sends single commands with 0x80 ([linux](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/gpu/drm/solomon/ssd130x.h#L24)).
- m5emu: modelled.

## Known discrepancies

Guesses of the model:

- The glass lights only with the charge pump on (no external VCC on the boards here).
- Contrast (81h) does not dim the picture.
- COM pin configuration (DAh) is not modelled: COM lines are taken as sequential.
- The module glass is taken as mounted half a turn from SEG0 / COM0, so that both remaps show it upright (as xiaozhi's boards drive it).

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: 18 firmware proofs reached it (16 with console checks, 18 with a golden picture) on 15 devices, of 24 on devices that carry it ([coverage](../../../../../docs/coverage.json)): transfers of each proof's run that reached the model, recorded by `scripts/regress.py --coverage`.
- E3: 5 unit tests in this directory; whether their expected values come from the datasheet or from the model is not reviewed yet.
- E3 (robustness): `tests/fuzz.rs` sends it any I2C transaction without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 4 entries under [Known discrepancies](#known-discrepancies).

## Datasheets

- [Datasheet (Adafruit copy)](https://cdn-shop.adafruit.com/datasheets/SSD1306.pdf)
- No official datasheet from the maker linked yet (the copies above are mirrors).

## Reference drivers

- [esp-idf: esp_lcd_panel_ssd1306.c](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/esp_lcd/src/esp_lcd_panel_ssd1306.c)
- [linux: ssd130x.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/gpu/drm/solomon/ssd130x.c)
- [LovyanGFX: Panel_SSD1306.inl](https://github.com/lovyan03/LovyanGFX/blob/6b09d5c3bec906ad1b4b736ef5bb0060f097cdf9/src/lgfx/v1/panel/Panel_SSD1306.inl)

## Devices using it (10 families, 12 variants)

[lceda/eda_robot_pro](../../../../../devices/lceda/src/eda_robot_pro), [nologo/xingzhi_cube](../../../../../devices/nologo/src/xingzhi_cube), [diy/bread_compact_esp32](../../../../../devices/diy/src/bread_compact_esp32), [diy/bread_compact_esp32_s3](../../../../../devices/diy/src/bread_compact_esp32_s3), [generic/hu_087](../../../../../devices/generic/src/hu_087), [kevin/box_1](../../../../../devices/kevin/src/box_1), [kevin/box_2](../../../../../devices/kevin/src/box_2), [qebabe/xiaoche](../../../../../devices/qebabe/src/xiaoche), [wk/esp32_s3_dev](../../../../../devices/wk/src/esp32_s3_dev) (option), [xmini/xmini_c3](../../../../../devices/xmini/src/xmini_c3)
