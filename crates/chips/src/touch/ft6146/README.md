# FT6146

FocalTech touch controller, I2C, I2C address 0x38.

## For the model

- TD_STATUS at 0x02 (point count), points from 0x03 in 6-byte records; chip ID at 0xA3, vendor ID at 0xA8.
- m5emu: chips/ft6336u.rs.

## Datasheets

- No official datasheet from the maker linked yet.

## Reference drivers

- [esp-bsp: lcd_touch/esp_lcd_touch_ft5x06](https://github.com/espressif/esp-bsp/tree/master/components/lcd_touch/esp_lcd_touch_ft5x06)
- [SensorLib: src/TouchDrvFocalTech.hpp](https://github.com/lewisxhe/SensorLib/blob/master/src/TouchDrvFocalTech.hpp)

## Devices using it (2 families, 2 variants)

[waveshare/esp32_c6_touch_amoled_1_43](../../../../../devices/waveshare/src/esp32_c6_touch_amoled_1_43), [waveshare/esp32_c6_touch_amoled_1_8](../../../../../devices/waveshare/src/esp32_c6_touch_amoled_1_8) (option)
