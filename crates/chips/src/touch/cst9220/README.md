# CST9220

Hynitron touch controller, I2C.

## For the model

- I2C 0x5A ([esp-iot-solution](https://github.com/espressif/esp-iot-solution/blob/11ba5269a35a5a37f1fdb9982352b26091bf7f94/components/display/lcd_touch/esp_lcd_touch_cst9220/include/esp_lcd_touch_cst9220.h#L47)); 16-bit register addresses: report 0xD000, sleep 0xD105, normal mode 0xD109, resolution 0xD1F8, chip ID 0xD224 ([driver](https://github.com/espressif/esp-iot-solution/blob/11ba5269a35a5a37f1fdb9982352b26091bf7f94/components/display/lcd_touch/esp_lcd_touch_cst9220/esp_lcd_touch_cst9220.c#L22)).
- Chip ID 0x9220, shared driver with the CST9217 ([SensorLib](https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/touch/TouchDrvCST92xx.hpp#L114)).
- m5emu: not modelled.

## Datasheets

- No official datasheet from the maker linked yet.

## Reference drivers

- [esp-iot-solution: esp_lcd_touch_cst9220](https://github.com/espressif/esp-iot-solution/tree/11ba5269a35a5a37f1fdb9982352b26091bf7f94/components/display/lcd_touch/esp_lcd_touch_cst9220)
- [SensorLib: TouchDrvCST92xx.cpp](https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/touch/TouchDrvCST92xx.cpp)

## Devices using it (3 families, 3 variants)

[espressif/esp_mosaico](../../../../../devices/espressif/src/esp_mosaico), [waveshare/esp32_s3_touch_amoled_2_16](../../../../../devices/waveshare/src/esp32_s3_touch_amoled_2_16), [waveshare/esp32_c6_touch_amoled_2_16](../../../../../devices/waveshare/src/esp32_c6_touch_amoled_2_16)
