# BF3901

BYD VGA camera sensor with an SPI video interface, not DVP ([esp_cam_sensor bf3901.c](https://github.com/espressif/esp-video-components/blob/76da506371ee468cc1c5ddac674f2ecb4098f158/esp_cam_sensor/sensors/bf3901/bf3901.c#L855)), SCCB address 0x6E ([esp_cam_sensor bf3901.h](https://github.com/espressif/esp-video-components/blob/76da506371ee468cc1c5ddac674f2ecb4098f158/esp_cam_sensor/sensors/bf3901/include/bf3901.h#L15)).

## For the model

- Chip ID 0xFC/0xFD reads 0x39/0x01 ([esp_cam_sensor bf3901_regs.h](https://github.com/espressif/esp-video-components/blob/76da506371ee468cc1c5ddac674f2ecb4098f158/esp_cam_sensor/sensors/bf3901/private_include/bf3901_regs.h#L18)).
- m5emu: not modelled.

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E0: not modelled; this directory documents the part for a future model.

## Datasheets

- No official datasheet from the maker linked yet.

## Reference drivers

- [esp_cam_sensor bf3901.c](https://github.com/espressif/esp-video-components/blob/76da506371ee468cc1c5ddac674f2ecb4098f158/esp_cam_sensor/sensors/bf3901/bf3901.c)

## Devices using it (1 families, 1 variants)

[waveshare/esp32_c5_touch_lcd_3_5](../../../../../devices/waveshare/src/esp32_c5_touch_lcd_3_5)
