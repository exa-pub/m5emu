# OV5647

OmniVision 5 MP camera sensor, MIPI-CSI, SCCB address 0x36 ([esp_cam_sensor ov5647.h](https://github.com/espressif/esp-video-components/blob/76da506371ee468cc1c5ddac674f2ecb4098f158/esp_cam_sensor/sensors/ov5647/include/ov5647.h#L14)).

## For the model

- 16-bit register addresses; chip ID 0x300A/0x300B reads 0x56/0x47 ([esp_cam_sensor ov5647_regs.h](https://github.com/espressif/esp-video-components/blob/76da506371ee468cc1c5ddac674f2ecb4098f158/esp_cam_sensor/sensors/ov5647/private_include/ov5647_regs.h#L15), [linux ov5647.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/media/i2c/ov5647.c#L66)).
- m5emu: not modelled.

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E0: not modelled; this directory documents the part for a future model.

## Datasheets

- No official datasheet from the maker linked yet.

## Reference drivers

- [esp_cam_sensor ov5647.c](https://github.com/espressif/esp-video-components/blob/76da506371ee468cc1c5ddac674f2ecb4098f158/esp_cam_sensor/sensors/ov5647/ov5647.c)
- [linux ov5647.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/media/i2c/ov5647.c)

## Devices using it (3 families, 3 variants)

[espressif/esp32_p4_function_ev_board](../../../../../devices/espressif/src/esp32_p4_function_ev_board), [seeed/sensecap_watcher](../../../../../devices/seeed/src/sensecap_watcher), [waveshare/esp32_p4_wifi6_touch_lcd_3_5](../../../../../devices/waveshare/src/esp32_p4_wifi6_touch_lcd_3_5)
