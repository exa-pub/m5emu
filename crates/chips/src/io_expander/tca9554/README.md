# TCA9554

Texas Instruments IO expander, I2C, I2C address 0x20-0x27 (TCA9554A: 0x38-0x3F).

## For the model

- 8-bit GPIO expander, four registers: 0 input, 1 output, 2 polarity, 3 configuration (1 = input, resets to 0xFF). Boards use it for LCD reset, power latches and amp enable.
- m5emu: not modelled.

## Datasheets

- [Datasheet (TI)](https://www.ti.com/lit/ds/symlink/tca9554.pdf)

## Reference drivers

- [esp-bsp: io_expander/esp_io_expander_tca9554](https://github.com/espressif/esp-bsp/tree/master/components/io_expander/esp_io_expander_tca9554)
- [linux: gpio/gpio-pca953x.c](https://github.com/torvalds/linux/blob/master/drivers/gpio/gpio-pca953x.c)

## Devices using it (14 families, 20 variants)

[espressif/esp32_s3_korvo_2](../../../../../devices/espressif/src/esp32_s3_korvo_2), [espressif/esp32_s3_lcd_ev_board](../../../../../devices/espressif/src/esp32_s3_lcd_ev_board), [waveshare/esp32_s3_touch_amoled_1_75](../../../../../devices/waveshare/src/esp32_s3_touch_amoled_1_75), [waveshare/esp32_s3_touch_amoled_1_8](../../../../../devices/waveshare/src/esp32_s3_touch_amoled_1_8), [waveshare/esp32_s3_touch_lcd_1_46](../../../../../devices/waveshare/src/esp32_s3_touch_lcd_1_46), [waveshare/esp32_s3_touch_lcd_1_85](../../../../../devices/waveshare/src/esp32_s3_touch_lcd_1_85), [waveshare/esp32_s3_touch_lcd_3_49](../../../../../devices/waveshare/src/esp32_s3_touch_lcd_3_49), [waveshare/esp32_s3_touch_lcd_3_5](../../../../../devices/waveshare/src/esp32_s3_touch_lcd_3_5), [waveshare/esp32_s3_touch_lcd_4b](../../../../../devices/waveshare/src/esp32_s3_touch_lcd_4b), [waveshare/esp32_c5_touch_lcd_1_69](../../../../../devices/waveshare/src/esp32_c5_touch_lcd_1_69), [waveshare/esp32_c6_epaper_1_54](../../../../../devices/waveshare/src/esp32_c6_epaper_1_54), [waveshare/esp32_c6_touch_amoled_1_43](../../../../../devices/waveshare/src/esp32_c6_touch_amoled_1_43), [waveshare/esp32_c6_touch_amoled_1_8](../../../../../devices/waveshare/src/esp32_c6_touch_amoled_1_8), [waveshare/esp32_touch_lcd_3_5](../../../../../devices/waveshare/src/esp32_touch_lcd_3_5)
