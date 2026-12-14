# SSD2683

Solomon Systech e-paper controller, SPI.

## For the model

- The Zectrix 4.2" board drives a 400x300 panel; its init uses UC81xx-style commands (0x00 panel setting, 0x04 power on, 0x10 data, 0x12 refresh) while partial updates use SSD16xx-style 0x44/0x45/0x4E windows ([xiaozhi](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/boards/zectrix/zectrix-s3-epaper-4.2/custom_lcd_display.cc#L754)). Which set the SSD2683 implements natively is unverified.
- m5emu: not modelled.

## Datasheets

- No official datasheet from the maker linked yet.

## Reference drivers

- [xiaozhi: zectrix-s3-epaper-4.2/custom_lcd_display.cc](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/boards/zectrix/zectrix-s3-epaper-4.2/custom_lcd_display.cc)

## Devices using it (1 families, 1 variants)

[zectrix/s3_epaper_4_2](../../../../../devices/zectrix/src/s3_epaper_4_2)
