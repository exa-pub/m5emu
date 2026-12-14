# FT5x06

FocalTech touch controller, I2C, I2C address 0x38.

## For the model

- TD_STATUS at 0x02 (point count), points from 0x03 in 6-byte records; chip ID at 0xA3, vendor ID at 0xA8.
- m5emu: chips/ft6336u.rs.

## Datasheets

- No official datasheet from the maker linked yet.

## Reference drivers

- [esp-bsp: lcd_touch/esp_lcd_touch_ft5x06](https://github.com/espressif/esp-bsp/tree/master/components/lcd_touch/esp_lcd_touch_ft5x06)
- [linux: touchscreen/edt-ft5x06.c](https://github.com/torvalds/linux/blob/master/drivers/input/touchscreen/edt-ft5x06.c)
- [LovyanGFX: touch/Touch_FT5x06.hpp](https://github.com/lovyan03/LovyanGFX/blob/master/src/lgfx/v1/touch/Touch_FT5x06.hpp)

## Devices using it (4 families, 4 variants)

[espressif/esp32_s3_lcd_ev_board](../../../../../devices/espressif/src/esp32_s3_lcd_ev_board), [chd/esp32_s3_box](../../../../../devices/chd/src/esp32_s3_box) (option), [lckfb/szpi_esp32_s3](../../../../../devices/lckfb/src/szpi_esp32_s3) (option), [waveshare/esp32_c6_touch_amoled_1_8](../../../../../devices/waveshare/src/esp32_c6_touch_amoled_1_8) (option)
