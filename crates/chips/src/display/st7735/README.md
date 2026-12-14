# ST7735

Sitronix display controller, SPI.

## For the model

- SPI TFT controller, 132x162 frame memory. MIPI DCS command set: CASET 0x2A, RASET 0x2B, RAMWR 0x2C, MADCTL 0x36, COLMOD 0x3A. m5emu: a PanelSpec (ST7735S 80x160 on the StickC).

## Datasheets

- [ST7735R datasheet (Adafruit copy)](https://cdn-shop.adafruit.com/datasheets/ST7735R_V0.2.pdf)
- No official datasheet from the maker linked yet (the copies above are mirrors).

## Reference drivers

- [Arduino_GFX: display/Arduino_ST7735.cpp](https://github.com/moononournation/Arduino_GFX/blob/master/src/display/Arduino_ST7735.cpp)
- [LovyanGFX: panel/Panel_ST7735.hpp](https://github.com/lovyan03/LovyanGFX/blob/master/src/lgfx/v1/panel/Panel_ST7735.hpp)
- [linux: sitronix/st7735r.c](https://github.com/torvalds/linux/blob/master/drivers/gpu/drm/sitronix/st7735r.c)
- [linux: fbtft/fb_st7735r.c](https://github.com/torvalds/linux/blob/master/drivers/staging/fbtft/fb_st7735r.c)

## Devices using it (9 families, 9 variants)

[m5stack/atoms3r_echo_base](../../../../../devices/m5stack/src/atoms3r_echo_base), [m5stack/atoms3r_echo_pyramid](../../../../../devices/m5stack/src/atoms3r_echo_pyramid), [espressif/esp_hi](../../../../../devices/espressif/src/esp_hi), [alientek/atk_dnesp32s3m](../../../../../devices/alientek/src/atk_dnesp32s3m) (option), [magiclick/magiclick_2p5](../../../../../devices/magiclick/src/magiclick_2p5) (option), [mixgo/nova](../../../../../devices/mixgo/src/nova), [waveshare/esp32_c6_lcd_0_85](../../../../../devices/waveshare/src/esp32_c6_lcd_0_85), [wdmomo/esp32_cgc](../../../../../devices/wdmomo/src/esp32_cgc), [xorigin/aipi_lite](../../../../../devices/xorigin/src/aipi_lite) (option)
