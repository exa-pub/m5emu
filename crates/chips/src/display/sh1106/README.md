# SH1106

Sino Wealth OLED controller, I2C or SPI. Modelled as a variant of the SSD1306 in [../ssd1306/mod.rs](../ssd1306/mod.rs): 132-column RAM, page addressing only, the 128-wide glass at column 2.

## For the model

- 132x64 RAM, page addressing only ([linux ssd130x](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/gpu/drm/solomon/ssd130x.c#L188)); a 128-wide panel sits at column 2 ([linux fbtft](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/staging/fbtft/fb_sh1106.c#L120)). Page address 0xB0+n, column low/high 0x0n/0x1n.
- I2C 0x3C as for the SSD1306 (unverified for this part in the code checked); control byte 0x00 command, 0x40 data.
- m5emu: modelled.

## Known discrepancies

Guesses of the model:

- The column counter wraps to the column last set at the end of the RAM (the datasheet was not checked).
- DC-DC (ADh) is accepted but the glass lights without it.

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: 2 firmware proofs reached it (1 with console checks, 2 with a golden picture) on 2 devices, of 2 on devices that carry it ([coverage](../../../../../docs/coverage.json)): transfers of each proof's run that reached the model, recorded by `scripts/regress.py --coverage`.
- E3: 5 unit tests of the shared model ([ssd1306](../ssd1306)); none for this variant.
- E3 (robustness): `tests/fuzz.rs` sends the shared model ([ssd1306](../ssd1306)) any I2C transaction without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 2 entries under [Known discrepancies](#known-discrepancies).

## Datasheets

- No official datasheet from the maker linked yet.

## Reference drivers

- [linux: ssd130x.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/gpu/drm/solomon/ssd130x.c)
- [linux: fb_sh1106.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/staging/fbtft/fb_sh1106.c)
- [Arduino_GFX: Arduino_SH1106.cpp](https://github.com/moononournation/Arduino_GFX/blob/e787ef37cb1549b22b0c96a89e13be27f2fab4ec/src/display/Arduino_SH1106.cpp)

## Devices using it (4 families, 4 variants)

[generic/minispeaker_0_96](../../../../../devices/generic/src/minispeaker_0_96), [qebabe/xiaoche](../../../../../devices/qebabe/src/xiaoche) (option), [raspiaudio/mangacast](../../../../../devices/raspiaudio/src/mangacast), [wk/esp32_s3_dev](../../../../../devices/wk/src/esp32_s3_dev) (option)
