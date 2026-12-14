# SHTC3

Sensirion environment / light sensor, I2C, I2C address 0x70.

## For the model

- Temperature/humidity; 16-bit commands (ID read 0xEFC8, wake 0x3517, sleep 0xB098), CRC-8 per word.
- m5emu: not modelled.

## Datasheets

- [Product page (Sensirion)](https://sensirion.com/products/catalog/SHTC3)

## Reference drivers

- [linux: hwmon/shtc1.c](https://github.com/torvalds/linux/blob/master/drivers/hwmon/shtc1.c)

## Devices using it (9 families, 10 variants)

[waveshare/esp32_s3_epaper_1_54](../../../../../devices/waveshare/src/esp32_s3_epaper_1_54), [waveshare/esp32_s3_epaper_3_97](../../../../../devices/waveshare/src/esp32_s3_epaper_3_97), [waveshare/esp32_s3_rgb_matrix](../../../../../devices/waveshare/src/esp32_s3_rgb_matrix), [waveshare/esp32_s3_rlcd_4_2](../../../../../devices/waveshare/src/esp32_s3_rlcd_4_2), [mixgo/nova](../../../../../devices/mixgo/src/nova) (option), [waveshare/esp32_c5_touch_lcd_2_8](../../../../../devices/waveshare/src/esp32_c5_touch_lcd_2_8), [waveshare/esp32_c5_touch_lcd_3_5](../../../../../devices/waveshare/src/esp32_c5_touch_lcd_3_5), [waveshare/esp32_c6_epaper_1_54](../../../../../devices/waveshare/src/esp32_c6_epaper_1_54), [waveshare/esp32_c6_touch_lcd_2_8](../../../../../devices/waveshare/src/esp32_c6_touch_lcd_2_8)
