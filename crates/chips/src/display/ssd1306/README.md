# SSD1306

Solomon Systech display controller, I2C, SPI (LCD) / I2C (OLED), I2C address 0x3C or 0x3D (I2C).

## For the model

- Monochrome OLED controller 128x64, page-addressed GDDRAM; I2C control byte 0x00 = command, 0x40 = data.
- m5emu: not modelled.

## Datasheets

- [Datasheet (Adafruit copy)](https://cdn-shop.adafruit.com/datasheets/SSD1306.pdf)
- No official datasheet from the maker linked yet (the copies above are mirrors).

## Reference drivers

- [esp-idf: src/esp_lcd_panel_ssd1306.c](https://github.com/espressif/esp-idf/blob/master/components/esp_lcd/src/esp_lcd_panel_ssd1306.c)
- [Arduino_GFX: display/Arduino_SSD1306.cpp](https://github.com/moononournation/Arduino_GFX/blob/master/src/display/Arduino_SSD1306.cpp)
- [LovyanGFX: panel/Panel_SSD1306.hpp](https://github.com/lovyan03/LovyanGFX/blob/master/src/lgfx/v1/panel/Panel_SSD1306.hpp)
- [linux: solomon/ssd130x.c](https://github.com/torvalds/linux/blob/master/drivers/gpu/drm/solomon/ssd130x.c)

## Devices using it (10 families, 12 variants)

[lceda/eda_robot_pro](../../../../../devices/lceda/src/eda_robot_pro), [nologo/xingzhi_cube](../../../../../devices/nologo/src/xingzhi_cube), [diy/bread_compact_esp32](../../../../../devices/diy/src/bread_compact_esp32), [diy/bread_compact_esp32_s3](../../../../../devices/diy/src/bread_compact_esp32_s3), [generic/hu_087](../../../../../devices/generic/src/hu_087), [kevin/box_1](../../../../../devices/kevin/src/box_1), [kevin/box_2](../../../../../devices/kevin/src/box_2), [qebabe/xiaoche](../../../../../devices/qebabe/src/xiaoche), [wk/esp32_s3_dev](../../../../../devices/wk/src/esp32_s3_dev) (option), [xmini/xmini_c3](../../../../../devices/xmini/src/xmini_c3)
