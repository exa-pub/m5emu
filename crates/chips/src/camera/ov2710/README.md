# OV2710

OmniVision 2 MP camera sensor, MIPI-CSI (the only port esp_cam_sensor offers, [esp_cam_sensor ov2710.c](https://github.com/espressif/esp-video-components/blob/76da506371ee468cc1c5ddac674f2ecb4098f158/esp_cam_sensor/sensors/ov2710/ov2710.c#L695)), SCCB address 0x36 ([esp_cam_sensor ov2710.h](https://github.com/espressif/esp-video-components/blob/76da506371ee468cc1c5ddac674f2ecb4098f158/esp_cam_sensor/sensors/ov2710/include/ov2710.h#L15)).

## For the model

- 16-bit register addresses; chip ID 0x300A/0x300B reads 0x27/0x10 ([esp_cam_sensor ov2710_regs.h](https://github.com/espressif/esp-video-components/blob/76da506371ee468cc1c5ddac674f2ecb4098f158/esp_cam_sensor/sensors/ov2710/private_include/ov2710_regs.h#L20)).
- m5emu: not modelled.

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E0: not modelled; this directory documents the part for a future model.

## Datasheets

- No official datasheet from the maker linked yet.

## Reference drivers

- [esp_cam_sensor ov2710.c](https://github.com/espressif/esp-video-components/blob/76da506371ee468cc1c5ddac674f2ecb4098f158/esp_cam_sensor/sensors/ov2710/ov2710.c)

## Devices using it (1 families, 1 variants)

[lilygo/t_display_p4](../../../../../devices/lilygo/src/t_display_p4)
