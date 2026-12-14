# CST3530

Hynitron touch controller, I2C.

## For the model

- I2C 0x1A in SensorLib ([SensorLib](https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/touch/TouchDrvCST3530.hpp#L37)); xiaozhi uses the Waveshare `esp_lcd_touch_cst3530` component's address constant (value not checked).
- Commands are 32-bit words written over I2C: read 0xD0070000, info 0xD0030000, clear 0xD00002AB, sleep 0xD00022AB; up to 5 fingers ([SensorLib](https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/touch/TouchDrvCST3530.hpp#L113)).
- A bad frame happens on real units: xiaozhi's CoreP4X board discards failed reads instead of aborting ([board](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/boards/m5stack/corep4x/m5stack_corep4x.cc#L205)).
- m5emu: not modelled.

## Datasheets

- No official datasheet from the maker linked yet.

## Reference drivers

- [SensorLib: TouchDrvCST3530.cpp](https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/touch/TouchDrvCST3530.cpp)
- [xiaozhi: m5stack_corep4x.cc](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/boards/m5stack/corep4x/m5stack_corep4x.cc)

## Devices using it (3 families, 3 variants)

[m5stack/corep4x](../../../../../devices/m5stack/src/corep4x), [waveshare/esp32_c5_touch_lcd_2_8](../../../../../devices/waveshare/src/esp32_c5_touch_lcd_2_8), [waveshare/esp32_c6_touch_lcd_2_8](../../../../../devices/waveshare/src/esp32_c6_touch_lcd_2_8)
