# ILI9341

Ilitek display controller, SPI, SPI (LCD) / I2C (OLED).

## For the model

- SPI TFT controller, 240x320. MIPI DCS command set: CASET 0x2A, RASET 0x2B, RAMWR 0x2C, MADCTL 0x36, COLMOD 0x3A.
- m5emu: not modelled.

## Datasheets

- [Datasheet (Adafruit copy)](https://cdn-shop.adafruit.com/datasheets/ILI9341.pdf)
- No official datasheet from the maker linked yet (the copies above are mirrors).

## Reference drivers

- [esp-bsp: lcd/esp_lcd_ili9341](https://github.com/espressif/esp-bsp/tree/master/components/lcd/esp_lcd_ili9341)
- [Arduino_GFX: display/Arduino_ILI9341.cpp](https://github.com/moononournation/Arduino_GFX/blob/master/src/display/Arduino_ILI9341.cpp)
- [LovyanGFX: panel/Panel_ILI9341.hpp](https://github.com/lovyan03/LovyanGFX/blob/master/src/lgfx/v1/panel/Panel_ILI9341.hpp)
- [linux: tiny/ili9341.c](https://github.com/torvalds/linux/blob/master/drivers/gpu/drm/tiny/ili9341.c)

## Devices using it (6 families, 6 variants)

[espressif/esp32_s3_korvo_2](../../../../../devices/espressif/src/esp32_s3_korvo_2), [dfrobot/unihiker_k10](../../../../../devices/dfrobot/src/unihiker_k10), [lcdwiki/es3c28p](../../../../../devices/lcdwiki/src/es3c28p), [xiaozhi_vietnam/s3_lcd_2_4_ml307](../../../../../devices/xiaozhi_vietnam/src/s3_lcd_2_4_ml307), [wk/esp32_s3_dev](../../../../../devices/wk/src/esp32_s3_dev) (option), [xiaozhi_vietnam/dtd](../../../../../devices/xiaozhi_vietnam/src/dtd)
