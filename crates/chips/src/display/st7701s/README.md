# ST7701S

Sitronix display controller, RGB, MIPI-DSI.

## For the model

- RGB (or MIPI-DSI) panel driver: initialised over 3-wire SPI, then pixels stream on the RGB bus with no frame memory in the chip.
- m5emu: not modelled.

## Datasheets

- No official datasheet from the maker linked yet.

## Reference drivers

- [esp-iot-solution: lcd/esp_lcd_st7701](https://github.com/espressif/esp-iot-solution/tree/master/components/display/lcd/esp_lcd_st7701)
- [linux: panel/panel-sitronix-st7701.c](https://github.com/torvalds/linux/blob/master/drivers/gpu/drm/panel/panel-sitronix-st7701.c)

## Devices using it (3 families, 3 variants)

[waveshare/esp32_s3_touch_lcd_4b](../../../../../devices/waveshare/src/esp32_s3_touch_lcd_4b), [guition/jc4880p443](../../../../../devices/guition/src/jc4880p443), [waveshare/esp32_p4_wifi6_touch_lcd](../../../../../devices/waveshare/src/esp32_p4_wifi6_touch_lcd) (option)
