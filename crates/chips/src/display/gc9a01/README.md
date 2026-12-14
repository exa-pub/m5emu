# GC9A01

GalaxyCore display controller, SPI, SPI (LCD) / I2C (OLED).

## For the model

- SPI TFT controller for 240x240 round panels. MIPI DCS command set: CASET 0x2A, RASET 0x2B, RAMWR 0x2C, MADCTL 0x36, COLMOD 0x3A.
- m5emu: not modelled.

## Datasheets

- [GC9A01A datasheet (BuyDisplay copy)](https://www.buydisplay.com/download/ic/GC9A01A.pdf)
- No official datasheet from the maker linked yet (the copies above are mirrors).

## Reference drivers

- [esp-bsp: lcd/esp_lcd_gc9a01](https://github.com/espressif/esp-bsp/tree/master/components/lcd/esp_lcd_gc9a01)
- [Arduino_GFX: display/Arduino_GC9A01.cpp](https://github.com/moononournation/Arduino_GFX/blob/master/src/display/Arduino_GC9A01.cpp)
- [LovyanGFX: panel/Panel_GC9A01.hpp](https://github.com/lovyan03/LovyanGFX/blob/master/src/lgfx/v1/panel/Panel_GC9A01.hpp)

## Devices using it (7 families, 7 variants)

[movecall/cuican](../../../../../devices/movecall/src/cuican), [movecall/moji](../../../../../devices/movecall/src/moji), [spotpear/ball](../../../../../devices/spotpear/src/ball), [spotpear/esp32_s3_ai_driver_board](../../../../../devices/spotpear/src/esp32_s3_ai_driver_board), [diy/electronbot](../../../../../devices/diy/src/electronbot), [magiclick/magiclick_c3](../../../../../devices/magiclick/src/magiclick_c3) (option), [wk/esp32_s3_dev](../../../../../devices/wk/src/esp32_s3_dev) (option)
