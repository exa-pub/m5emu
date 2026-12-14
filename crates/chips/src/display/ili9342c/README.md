# ILI9342C

Ilitek display controller, SPI.

## For the model

- SPI TFT controller, 320x240 (the ILI9341 with landscape scan). MIPI DCS command set: CASET 0x2A, RASET 0x2B, RAMWR 0x2C, MADCTL 0x36, COLMOD 0x3A. m5emu: a PanelSpec (Core, Core2); RDDID low byte 0xE3 on the Core2.

## Datasheets

- [Datasheet (M5Stack copy)](https://m5stack.oss-cn-shenzhen.aliyuncs.com/resource/docs/datasheet/core/ILI9342C-ILITEK.pdf)
- No official datasheet from the maker linked yet (the copies above are mirrors).

## Reference drivers

- [Arduino_GFX: display/Arduino_ILI9342.cpp](https://github.com/moononournation/Arduino_GFX/blob/master/src/display/Arduino_ILI9342.cpp)
- [LovyanGFX: panel/Panel_ILI9342.hpp](https://github.com/lovyan03/LovyanGFX/blob/master/src/lgfx/v1/panel/Panel_ILI9342.hpp)
- [M5GFX: panel/Panel_ILI9342.hpp](https://github.com/m5stack/M5GFX/blob/master/src/lgfx/v1/panel/Panel_ILI9342.hpp)

## Devices using it (5 families, 5 variants)

[espressif/esp32_s3_box](../../../../../devices/espressif/src/esp32_s3_box), [espressif/esp32_s3_box_3](../../../../../devices/espressif/src/esp32_s3_box_3), [m5stack/cores3](../../../../../devices/m5stack/src/cores3), [m5stack/stackchan](../../../../../devices/m5stack/src/stackchan), [m5stack/core2](../../../../../devices/m5stack/src/core2)
