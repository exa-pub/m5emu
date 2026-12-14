# TT21100

Parade touch controller, I2C.

## For the model

- I2C 0x24 ([esp-bsp](https://github.com/espressif/esp-bsp/blob/850ee485e9b03c32bc2a2bbc433dbfe98c132a6d/components/lcd_touch/esp_lcd_touch_tt21100/include/esp_lcd_touch_tt21100.h#L39)).
- No register pointer on reads: the host reads a 2-byte little-endian length, then that many bytes; length 14 is a button report, otherwise a 7-byte header plus 10 bytes per touch ([esp-bsp](https://github.com/espressif/esp-bsp/blob/850ee485e9b03c32bc2a2bbc433dbfe98c132a6d/components/lcd_touch/esp_lcd_touch_tt21100/esp_lcd_touch_tt21100.c#L207)). Power save is a write to 16-bit register 0x0500.
- m5emu: not modelled.

## Datasheets

- No official datasheet from the maker linked yet.

## Reference drivers

- [esp-bsp: esp_lcd_touch_tt21100](https://github.com/espressif/esp-bsp/tree/850ee485e9b03c32bc2a2bbc433dbfe98c132a6d/components/lcd_touch/esp_lcd_touch_tt21100)
- [LovyanGFX: Touch_TT21xxx.inl](https://github.com/lovyan03/LovyanGFX/blob/6b09d5c3bec906ad1b4b736ef5bb0060f097cdf9/src/lgfx/v1/touch/Touch_TT21xxx.inl)

## Devices using it (3 families, 3 variants)

[espressif/esp32_s3_box](../../../../../devices/espressif/src/esp32_s3_box), [espressif/esp32_s3_box_3](../../../../../devices/espressif/src/esp32_s3_box_3), [espressif/esp32_s3_korvo_2](../../../../../devices/espressif/src/esp32_s3_korvo_2)
