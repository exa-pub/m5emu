# ST7796

Sitronix display controller, SPI.

## For the model

- SPI TFT controller, 320x480. MIPI DCS command set: CASET 0x2A, RASET 0x2B, RAMWR 0x2C, MADCTL 0x36, COLMOD 0x3A.
- m5emu: not modelled.

## Datasheets

- [ST7796S_Datasheet.pdf](https://cdn.static.spotpear.com/uploads/picture/learn/ESP32/ESP32S3-MAX35-Only-Board/ST7796S_Datasheet.pdf) (cdn.static.spotpear.com copy, from the research)
- [ST7796S_Datasheet.pdf](https://files.waveshare.com/wiki/common/ST7796S_Datasheet.pdf) (files.waveshare.com copy, from the research)
- [ST7796S-Sitronix.pdf](https://github.com/Freenove/Freenove_ESP32_S3_Display/blob/main/Datasheet/ST7796S-Sitronix.pdf) (github.com copy, from the research)
- No official datasheet from the maker linked yet (the copies above are mirrors).

## Reference drivers

- [esp-bsp: lcd/esp_lcd_st7796](https://github.com/espressif/esp-bsp/tree/master/components/lcd/esp_lcd_st7796)
- [Arduino_GFX: display/Arduino_ST7796.cpp](https://github.com/moononournation/Arduino_GFX/blob/master/src/display/Arduino_ST7796.cpp)
- [LovyanGFX: panel/Panel_ST7796.hpp](https://github.com/lovyan03/LovyanGFX/blob/master/src/lgfx/v1/panel/Panel_ST7796.hpp)

## Devices using it (8 families, 8 variants)

[lcdwiki/es3c40p](../../../../../devices/lcdwiki/src/es3c40p), [lilygo/t_display_s3_pro_mvsr_lora](../../../../../devices/lilygo/src/t_display_s3_pro_mvsr_lora), [spotpear/tv](../../../../../devices/spotpear/src/tv), [waveshare/esp32_p4_wifi6_touch_lcd_3_5](../../../../../devices/waveshare/src/esp32_p4_wifi6_touch_lcd_3_5), [waveshare/esp32_s3_touch_lcd_3_5](../../../../../devices/waveshare/src/esp32_s3_touch_lcd_3_5), [waveshare/esp32_c5_touch_lcd_3_5](../../../../../devices/waveshare/src/esp32_c5_touch_lcd_3_5), [waveshare/esp32_s3_cam](../../../../../devices/waveshare/src/esp32_s3_cam) (option), [waveshare/esp32_touch_lcd_3_5](../../../../../devices/waveshare/src/esp32_touch_lcd_3_5)
