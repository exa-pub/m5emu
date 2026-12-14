# ST7701S

Sitronix display controller, RGB or MIPI-DSI.

## For the model

- 3-wire SPI for commands plus parallel RGB for pixels, or MIPI-DSI ([esp-iot-solution README](https://github.com/espressif/esp-iot-solution/blob/11ba5269a35a5a37f1fdb9982352b26091bf7f94/components/display/lcd/esp_lcd_st7701/README.md#L30)).
- Command pages selected with `FF 77 01 00 00 BKx` ([driver](https://github.com/espressif/esp-iot-solution/blob/11ba5269a35a5a37f1fdb9982352b26091bf7f94/components/display/lcd/esp_lcd_st7701/priv_include/esp_lcd_st7701_interface.h#L20)).
- m5emu: not modelled.

## Datasheets

- [ST7701S spec V1.4 (Espressif copy)](https://dl.espressif.com/AE/esp-iot-solution/ST7701S_SPEC_%20V1.4.pdf)
- No official datasheet from the maker linked yet (the copies above are mirrors).

## Reference drivers

- [esp-iot-solution: esp_lcd_st7701](https://github.com/espressif/esp-iot-solution/tree/11ba5269a35a5a37f1fdb9982352b26091bf7f94/components/display/lcd/esp_lcd_st7701)
- [linux: panel-sitronix-st7701.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/gpu/drm/panel/panel-sitronix-st7701.c)

## Devices using it (3 families, 3 variants)

[waveshare/esp32_s3_touch_lcd_4b](../../../../../devices/waveshare/src/esp32_s3_touch_lcd_4b), [guition/jc4880p443](../../../../../devices/guition/src/jc4880p443), [waveshare/esp32_p4_wifi6_touch_lcd](../../../../../devices/waveshare/src/esp32_p4_wifi6_touch_lcd) (option)
