# CST9217

Hynitron touch controller, I2C.

## For the model

- I2C 0x5A, 16-bit register addresses (report at 0xD000, mode commands 0xD1xx), chip ID 0x9217, 2 fingers ([SensorLib](https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/touch/TouchDrvCST92xx.hpp#L36)); the same driver covers the CST9220.
- xiaozhi uses the Waveshare `esp_lcd_touch_cst9217` component ([board](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/boards/waveshare/esp32-s3-touch-amoled-1.75/esp32-s3-touch-amoled-1.75.cc#L288)).
- m5emu: not modelled.

## Datasheets

- No official datasheet from the maker linked yet.

## Reference drivers

- [SensorLib: TouchDrvCST92xx.cpp](https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/touch/TouchDrvCST92xx.cpp)

## Devices using it (2 families, 2 variants)

[waveshare/esp32_s3_touch_amoled_1_75](../../../../../devices/waveshare/src/esp32_s3_touch_amoled_1_75), [waveshare/esp32_c6_touch_amoled_2_16](../../../../../devices/waveshare/src/esp32_c6_touch_amoled_2_16) (option)
