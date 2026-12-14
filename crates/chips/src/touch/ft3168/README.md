# FT3168

FocalTech touch controller, I2C, I2C address 0x38.

## For the model

- TD_STATUS at 0x02 (point count), points from 0x03 in 6-byte records; chip ID at 0xA3, vendor ID at 0xA8 (FocalTech FT5x06/FT6x36 protocol).
- m5emu: chips/ft6336u.rs.

## Datasheets

- [FT3168.pdf](https://files.waveshare.com/wiki/common/FT3168.pdf) (files.waveshare.com copy, from the research)
- No official datasheet from the maker linked yet (the copies above are mirrors).

## Reference drivers

- [esp-bsp: lcd_touch/esp_lcd_touch_ft5x06](https://github.com/espressif/esp-bsp/tree/master/components/lcd_touch/esp_lcd_touch_ft5x06)
- [SensorLib: src/TouchDrvFocalTech.hpp](https://github.com/lewisxhe/SensorLib/blob/master/src/TouchDrvFocalTech.hpp)

## Devices using it (4 families, 4 variants)

[waveshare/esp32_s3_touch_amoled_1_8](../../../../../devices/waveshare/src/esp32_s3_touch_amoled_1_8), [waveshare/esp32_s3_touch_amoled_2_06](../../../../../devices/waveshare/src/esp32_s3_touch_amoled_2_06), [waveshare/esp32_c6_touch_amoled_1_8](../../../../../devices/waveshare/src/esp32_c6_touch_amoled_1_8), [waveshare/esp32_c6_touch_amoled_2_06](../../../../../devices/waveshare/src/esp32_c6_touch_amoled_2_06)
