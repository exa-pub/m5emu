# GT911

Goodix touch controller, I2C, I2C address 0x5D or 0x14 (chosen by the INT level at reset).

## For the model

- 16-bit register addresses. Product ID "911" at 0x8140, status at 0x814E (bit 7 = data ready, firmware writes 0 to clear), points from 0x814F; config block 0x8047-0x80FF with checksum.
- m5emu: not modelled.

## Datasheets

- [GT911_Datasheet.pdf](https://cdn.static.spotpear.com/uploads/picture/learn/ESP32/ESP32S3-MAX35-Only-Board/GT911_Datasheet.pdf) (cdn.static.spotpear.com copy, from the research)
- No official datasheet from the maker linked yet (the copies above are mirrors).

## Reference drivers

- [esp-bsp: lcd_touch/esp_lcd_touch_gt911](https://github.com/espressif/esp-bsp/tree/master/components/lcd_touch/esp_lcd_touch_gt911)
- [linux: touchscreen/goodix.c](https://github.com/torvalds/linux/blob/master/drivers/input/touchscreen/goodix.c)
- [SensorLib: src/TouchDrvGT911.hpp](https://github.com/lewisxhe/SensorLib/blob/master/src/TouchDrvGT911.hpp)
- [LovyanGFX: touch/Touch_GT911.hpp](https://github.com/lovyan03/LovyanGFX/blob/master/src/lgfx/v1/touch/Touch_GT911.hpp)

## Devices using it (17 families, 17 variants)

[espressif/esp32_p4_function_ev_board](../../../../../devices/espressif/src/esp32_p4_function_ev_board), [m5stack/tab5](../../../../../devices/m5stack/src/tab5), [espressif/esp32_s3_box_3](../../../../../devices/espressif/src/esp32_s3_box_3) (option), [espressif/esp32_s3_korvo_2](../../../../../devices/espressif/src/esp32_s3_korvo_2) (option), [guition/jc1060p470](../../../../../devices/guition/src/jc1060p470), [rymcu/bigsmart](../../../../../devices/rymcu/src/bigsmart), [spotpear/tv](../../../../../devices/spotpear/src/tv), [waveshare/esp32_p4_86_panel](../../../../../devices/waveshare/src/esp32_p4_86_panel), [waveshare/esp32_p4_wifi6_touch_lcd](../../../../../devices/waveshare/src/esp32_p4_wifi6_touch_lcd), [waveshare/esp32_s3_touch_lcd_4_3c](../../../../../devices/waveshare/src/esp32_s3_touch_lcd_4_3c), [waveshare/esp32_s3_touch_lcd_4b](../../../../../devices/waveshare/src/esp32_s3_touch_lcd_4b), [waveshare/esp32_s3_touch_lcd_7c](../../../../../devices/waveshare/src/esp32_s3_touch_lcd_7c), [wireless_tag/wtp4c5mp07s](../../../../../devices/wireless_tag/src/wtp4c5mp07s), [chd/esp32_s3_box](../../../../../devices/chd/src/esp32_s3_box) (option), [guition/jc4827w543](../../../../../devices/guition/src/jc4827w543), [guition/jc4880p443](../../../../../devices/guition/src/jc4880p443), [seeed/reterminal_sticky](../../../../../devices/seeed/src/reterminal_sticky)
