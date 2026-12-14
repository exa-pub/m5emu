# QMI8658

QST IMU / motion, I2C, I2C address 0x6B (0x6A with SA0 low).

## For the model

- 6-axis IMU; WHO_AM_I register 0x00 reads 0x05.
- m5emu: not modelled.

## Datasheets

- [QMI8658A datasheet rev A (Waveshare copy)](https://files.waveshare.com/upload/5/5f/QMI8658A_Datasheet_Rev_A.pdf)
- No official datasheet from the maker linked yet (the copies above are mirrors).

## Reference drivers

- [SensorLib: src/SensorQMI8658.hpp](https://github.com/lewisxhe/SensorLib/blob/master/src/SensorQMI8658.hpp)

## Devices using it (30 families, 35 variants)

[alientek/atk_dnesp32s3_box](../../../../../devices/alientek/src/atk_dnesp32s3_box), [cyberai/vocat](../../../../../devices/cyberai/src/vocat), [labplus/mpython_v3](../../../../../devices/labplus/src/mpython_v3), [lckfb/szpi_esp32_s3](../../../../../devices/lckfb/src/szpi_esp32_s3), [rymcu/bigsmart](../../../../../devices/rymcu/src/bigsmart), [waveshare/esp32_s3_epaper_3_97](../../../../../devices/waveshare/src/esp32_s3_epaper_3_97), [waveshare/esp32_s3_rgb_matrix](../../../../../devices/waveshare/src/esp32_s3_rgb_matrix), [waveshare/esp32_s3_touch_amoled_1_75](../../../../../devices/waveshare/src/esp32_s3_touch_amoled_1_75), [waveshare/esp32_s3_touch_amoled_1_8](../../../../../devices/waveshare/src/esp32_s3_touch_amoled_1_8), [waveshare/esp32_s3_touch_amoled_2_06](../../../../../devices/waveshare/src/esp32_s3_touch_amoled_2_06), [waveshare/esp32_s3_touch_amoled_2_16](../../../../../devices/waveshare/src/esp32_s3_touch_amoled_2_16), [waveshare/esp32_s3_touch_lcd_1_46](../../../../../devices/waveshare/src/esp32_s3_touch_lcd_1_46), [waveshare/esp32_s3_touch_lcd_1_54](../../../../../devices/waveshare/src/esp32_s3_touch_lcd_1_54), [waveshare/esp32_s3_touch_lcd_1_83](../../../../../devices/waveshare/src/esp32_s3_touch_lcd_1_83), [waveshare/esp32_s3_touch_lcd_1_85](../../../../../devices/waveshare/src/esp32_s3_touch_lcd_1_85), [waveshare/esp32_s3_touch_lcd_3_49](../../../../../devices/waveshare/src/esp32_s3_touch_lcd_3_49), [waveshare/esp32_s3_touch_lcd_3_5](../../../../../devices/waveshare/src/esp32_s3_touch_lcd_3_5), [waveshare/esp32_s3_touch_lcd_4b](../../../../../devices/waveshare/src/esp32_s3_touch_lcd_4b), [lckfb/szpi_esp32_c3](../../../../../devices/lckfb/src/szpi_esp32_c3), [waveshare/esp32_c5_touch_lcd_1_69](../../../../../devices/waveshare/src/esp32_c5_touch_lcd_1_69), [waveshare/esp32_c5_touch_lcd_2_8](../../../../../devices/waveshare/src/esp32_c5_touch_lcd_2_8), [waveshare/esp32_c5_touch_lcd_3_5](../../../../../devices/waveshare/src/esp32_c5_touch_lcd_3_5), [waveshare/esp32_c6_lcd_1_69](../../../../../devices/waveshare/src/esp32_c6_lcd_1_69), [waveshare/esp32_c6_touch_amoled_1_43](../../../../../devices/waveshare/src/esp32_c6_touch_amoled_1_43), [waveshare/esp32_c6_touch_amoled_1_8](../../../../../devices/waveshare/src/esp32_c6_touch_amoled_1_8), [waveshare/esp32_c6_touch_amoled_2_06](../../../../../devices/waveshare/src/esp32_c6_touch_amoled_2_06), [waveshare/esp32_c6_touch_amoled_2_16](../../../../../devices/waveshare/src/esp32_c6_touch_amoled_2_16), [waveshare/esp32_c6_touch_lcd_1_54](../../../../../devices/waveshare/src/esp32_c6_touch_lcd_1_54), and 2 more: see [docs/devices.md](../../../../../docs/devices.md).
