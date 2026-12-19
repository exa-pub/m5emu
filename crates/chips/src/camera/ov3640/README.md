# OV3640

OmniVision 3 MP camera sensor, DVP, SCCB address 0x3C ([esp32-camera sensor.h](https://github.com/espressif/esp32-camera/blob/823cf9d4056e47a926a095d9f7a3a250a9ee99cd/driver/include/sensor.h#L67)).

## For the model

- 16-bit register addresses; chip ID 0x300A/0x300B reads 0x36/0x40 ([esp32-camera ov3640.c](https://github.com/espressif/esp32-camera/blob/823cf9d4056e47a926a095d9f7a3a250a9ee99cd/sensors/ov3640.c#L1239)).
- m5emu: not modelled.

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E0: not modelled; this directory documents the part for a future model.

## Datasheets

- No official datasheet from the maker linked yet.

## Reference drivers

- [esp32-camera ov3640.c](https://github.com/espressif/esp32-camera/blob/823cf9d4056e47a926a095d9f7a3a250a9ee99cd/sensors/ov3640.c)
- [esp_cam_sensor ov3640](https://github.com/espressif/esp-video-components/tree/76da506371ee468cc1c5ddac674f2ecb4098f158/esp_cam_sensor/sensors/ov3640/)

## Devices using it (1 families, 1 variants)

[espressif/esp_mosaico](../../../../../devices/espressif/src/esp_mosaico)
