# CST816

Hynitron touch controller, I2C, I2C address 0x15.

## For the model

- Gesture at 0x01, finger count at 0x02, X/Y from 0x03; chip ID at 0xA7 (0xB4 CST816S, 0xB5 CST816T, 0xB6 CST816D). Sleeps after a while and answers again only after a touch or reset.
- m5emu: not modelled.

## Datasheets

- [CST816S datasheet (Waveshare copy)](https://files.waveshare.com/upload/5/51/CST816S_Datasheet_EN.pdf)
- [CST816S datasheet v1.3 (BuyDisplay copy)](https://www.buydisplay.com/download/ic/DS-CST816S_DS_V1.3.pdf)
- No official datasheet from the maker linked yet (the copies above are mirrors).

## Reference drivers

- [esp-bsp: lcd_touch/esp_lcd_touch_cst816s](https://github.com/espressif/esp-bsp/tree/master/components/lcd_touch/esp_lcd_touch_cst816s)
- [linux: touchscreen/hynitron-cst816x.c](https://github.com/torvalds/linux/blob/master/drivers/input/touchscreen/hynitron-cst816x.c)
- [SensorLib: src/TouchDrvCSTXXX.hpp](https://github.com/lewisxhe/SensorLib/blob/master/src/TouchDrvCSTXXX.hpp)
- [LovyanGFX: touch/Touch_CSTxxx.hpp](https://github.com/lovyan03/LovyanGFX/blob/master/src/lgfx/v1/touch/Touch_CSTxxx.hpp)

## Devices using it (19 families, 23 variants)

[espressif/esp_vocat](../../../../../devices/espressif/src/esp_vocat), [espressif/esp_sensairshuttle](../../../../../devices/espressif/src/esp_sensairshuttle), [assistant_core/box_2_0_touch](../../../../../devices/assistant_core/src/box_2_0_touch), [cyberai/vocat](../../../../../devices/cyberai/src/vocat), [guition/taiji_pi_s3](../../../../../devices/guition/src/taiji_pi_s3), [kevin/sp_dev](../../../../../devices/kevin/src/sp_dev), [lilygo/t_cameraplus_s3](../../../../../devices/lilygo/src/t_cameraplus_s3), [lilygo/t_circle_s3](../../../../../devices/lilygo/src/t_circle_s3), [nologo/xingzhi_metal_1_54](../../../../../devices/nologo/src/xingzhi_metal_1_54), [spotpear/ball](../../../../../devices/spotpear/src/ball), [spotpear/esp32_s3_ai_driver_board](../../../../../devices/spotpear/src/esp32_s3_ai_driver_board), [waveshare/esp32_s3_touch_lcd_1_54](../../../../../devices/waveshare/src/esp32_s3_touch_lcd_1_54), [waveshare/esp32_s3_touch_lcd_1_83](../../../../../devices/waveshare/src/esp32_s3_touch_lcd_1_83), [waveshare/esp32_s3_touch_lcd_1_85](../../../../../devices/waveshare/src/esp32_s3_touch_lcd_1_85), [guition/jc3636k718c](../../../../../devices/guition/src/jc3636k718c), [waveshare/esp32_c5_touch_lcd_1_69](../../../../../devices/waveshare/src/esp32_c5_touch_lcd_1_69), [waveshare/esp32_c6_touch_amoled_1_8](../../../../../devices/waveshare/src/esp32_c6_touch_amoled_1_8) (option), [waveshare/esp32_c6_touch_lcd_1_54](../../../../../devices/waveshare/src/esp32_c6_touch_lcd_1_54), [waveshare/esp32_c6_touch_lcd_1_83](../../../../../devices/waveshare/src/esp32_c6_touch_lcd_1_83)
