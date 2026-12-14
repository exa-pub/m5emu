# FT6336

FocalTech touch controller, I2C, I2C address 0x38.

## For the model

- TD_STATUS at 0x02 (point count), points from 0x03 in 6-byte records; chip ID at 0xA3, vendor ID at 0xA8. m5emu models the FT6336U (Core2); the model also stands for the FT5x06/FT6x36 family.

## Datasheets

- [FT6336U application note (register map, Core Electronics copy)](https://core-electronics.com.au/attachments/localcontent/FT6336UAppNote_192908d4091.pdf)
- No official datasheet from the maker linked yet (the copies above are mirrors).

## Reference drivers

- [esp-bsp: lcd_touch/esp_lcd_touch_ft5x06](https://github.com/espressif/esp-bsp/tree/master/components/lcd_touch/esp_lcd_touch_ft5x06)
- [esp-iot-solution: lcd_touch/esp_lcd_touch_ft6336u](https://github.com/espressif/esp-iot-solution/tree/master/components/display/lcd_touch/esp_lcd_touch_ft6336u)
- [linux: touchscreen/edt-ft5x06.c](https://github.com/torvalds/linux/blob/master/drivers/input/touchscreen/edt-ft5x06.c)
- [SensorLib: src/TouchDrvFT6X36.hpp](https://github.com/lewisxhe/SensorLib/blob/master/src/TouchDrvFT6X36.hpp)
- [LovyanGFX: touch/Touch_FT5x06.hpp](https://github.com/lovyan03/LovyanGFX/blob/master/src/lgfx/v1/touch/Touch_FT5x06.hpp)

## Devices using it (12 families, 12 variants)

[m5stack/cores3](../../../../../devices/m5stack/src/cores3), [m5stack/stackchan](../../../../../devices/m5stack/src/stackchan), [m5stack/core2](../../../../../devices/m5stack/src/core2), [chd/esp32_s3_box](../../../../../devices/chd/src/esp32_s3_box), [lcdwiki/es3c28p](../../../../../devices/lcdwiki/src/es3c28p), [lcdwiki/es3c40p](../../../../../devices/lcdwiki/src/es3c40p), [lckfb/szpi_esp32_s3](../../../../../devices/lckfb/src/szpi_esp32_s3), [waveshare/esp32_p4_wifi6_touch_lcd_3_5](../../../../../devices/waveshare/src/esp32_p4_wifi6_touch_lcd_3_5), [waveshare/esp32_s3_touch_lcd_3_5](../../../../../devices/waveshare/src/esp32_s3_touch_lcd_3_5), [lckfb/szpi_esp32_c3](../../../../../devices/lckfb/src/szpi_esp32_c3), [waveshare/esp32_c5_touch_lcd_3_5](../../../../../devices/waveshare/src/esp32_c5_touch_lcd_3_5), [waveshare/esp32_touch_lcd_3_5](../../../../../devices/waveshare/src/esp32_touch_lcd_3_5)
