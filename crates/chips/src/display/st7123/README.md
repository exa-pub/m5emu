# ST7123

Sitronix TDDI controller (display and touch), MIPI-DSI.

## For the model

- Touch on I2C 0x55 ([esp-iot-solution](https://github.com/espressif/esp-iot-solution/blob/11ba5269a35a5a37f1fdb9982352b26091bf7f94/components/display/lcd_touch/esp_lcd_touch_st7123/include/esp_lcd_touch_st7123.h#L31)), 16-bit register addresses; register 0x0000 reads 3 on the ST7123, 1 on the ST7121 ([xiaozhi](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/boards/m5stack/tab5/m5stack_tab5.cc#L183)).
- esp-iot-solution ships a 1560x720 timing ([header](https://github.com/espressif/esp-iot-solution/blob/11ba5269a35a5a37f1fdb9982352b26091bf7f94/components/display/lcd/esp_lcd_st7123/include/esp_lcd_st7123.h#L101)); xiaozhi's Tab5 config is 720x1280 for every panel ([config.h](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/boards/m5stack/tab5/config.h#L38)).
- m5emu: not modelled.

## Datasheets

- [ST7123_SPEC_Preliminary_V0.5.pdf](https://m5stack-doc.oss-cn-shenzhen.aliyuncs.com/1132/ST7123_SPEC_Preliminary_V0.5.pdf) (m5stack-doc.oss-cn-shenzhen.aliyuncs.com copy, from the research)
- [ST7123 TDDI interface protocol V01.11 (Espressif copy)](https://dl.espressif.com/AE/esp-iot-solution/ST7123+TDDI+Interface+Protocol+V01.11.pdf)
- No official datasheet from the maker linked yet (the copies above are mirrors).

## Reference drivers

- [esp-iot-solution: esp_lcd_st7123](https://github.com/espressif/esp-iot-solution/tree/11ba5269a35a5a37f1fdb9982352b26091bf7f94/components/display/lcd/esp_lcd_st7123)
- [esp-iot-solution: esp_lcd_touch_st7123](https://github.com/espressif/esp-iot-solution/tree/11ba5269a35a5a37f1fdb9982352b26091bf7f94/components/display/lcd_touch/esp_lcd_touch_st7123)
- [xiaozhi: m5stack_tab5.cc](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/boards/m5stack/tab5/m5stack_tab5.cc)

## Devices using it (1 families, 1 variants)

[m5stack/tab5](../../../../../devices/m5stack/src/tab5) (option)
