# BF3901

BYD VGA camera sensor with an SPI video interface, not DVP ([esp_cam_sensor bf3901.c](https://github.com/espressif/esp-video-components/blob/76da506371ee468cc1c5ddac674f2ecb4098f158/esp_cam_sensor/sensors/bf3901/bf3901.c#L855)), SCCB
address 0x6E ([esp_cam_sensor bf3901.h](https://github.com/espressif/esp-video-components/blob/76da506371ee468cc1c5ddac674f2ecb4098f158/esp_cam_sensor/sensors/bf3901/include/bf3901.h#L15)).

## For the model

- Chip ID 0xFC/0xFD reads 0x39/0x01 ([esp_cam_sensor bf3901_regs.h](https://github.com/espressif/esp-video-components/blob/76da506371ee468cc1c5ddac674f2ecb4098f158/esp_cam_sensor/sensors/bf3901/private_include/bf3901_regs.h#L18)).
- m5emu: not modelled.

## Correctness

[Evidence](../../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (other bullets are kept):

- E0: not modelled; this directory documents the part for a future model.

## Datasheets

- No datasheet from the maker is linked.

## Reference drivers

- [esp_cam_sensor bf3901.c](https://github.com/espressif/esp-video-components/blob/76da506371ee468cc1c5ddac674f2ecb4098f158/esp_cam_sensor/sensors/bf3901/bf3901.c)
