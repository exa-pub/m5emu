# SH1106

Sino Wealth display controller, I2C, SPI (LCD) / I2C (OLED), I2C address 0x3C (I2C).

## For the model

- Monochrome OLED controller, 132x64 RAM (SSD1306-like, page addressing only).
- m5emu: not modelled.

## Datasheets

- No official datasheet from the maker linked yet.

## Reference drivers

- [Arduino_GFX: display/Arduino_SH1106.cpp](https://github.com/moononournation/Arduino_GFX/blob/master/src/display/Arduino_SH1106.cpp)
- [linux: solomon/ssd130x.c](https://github.com/torvalds/linux/blob/master/drivers/gpu/drm/solomon/ssd130x.c)
- [linux: fbtft/fb_sh1106.c](https://github.com/torvalds/linux/blob/master/drivers/staging/fbtft/fb_sh1106.c)

## Devices using it (4 families, 4 variants)

[generic/minispeaker_0_96](../../../../../devices/generic/src/minispeaker_0_96), [qebabe/xiaoche](../../../../../devices/qebabe/src/xiaoche) (option), [raspiaudio/mangacast](../../../../../devices/raspiaudio/src/mangacast), [wk/esp32_s3_dev](../../../../../devices/wk/src/esp32_s3_dev) (option)
