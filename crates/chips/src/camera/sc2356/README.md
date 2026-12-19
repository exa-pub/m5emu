# SC2356

SmartSens 2 MP camera sensor, MIPI-CSI.

## For the model

- The esp-bsp Tab5 BSP drives the Tab5 SC2356 with the SC202CS driver ([esp-bsp m5stack_tab5.h](https://github.com/espressif/esp-bsp/blob/850ee485e9b03c32bc2a2bbc433dbfe98c132a6d/bsp/m5stack_tab5/include/bsp/m5stack_tab5.h#L525)): SCCB address 0x36, chip ID 0x3107/0x3108 reads 0xEB/0x52 ([esp_cam_sensor sc202cs.h](https://github.com/espressif/esp-video-components/blob/76da506371ee468cc1c5ddac674f2ecb4098f158/esp_cam_sensor/sensors/sc202cs/include/sc202cs.h#L15)).
- m5emu: not modelled.

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E0: not modelled; this directory documents the part for a future model.

## Datasheets

- No official datasheet from the maker linked yet.

## Reference drivers

- [esp_cam_sensor sc202cs.c](https://github.com/espressif/esp-video-components/blob/76da506371ee468cc1c5ddac674f2ecb4098f158/esp_cam_sensor/sensors/sc202cs/sc202cs.c)

## Devices using it (1 families, 1 variants)

[m5stack/tab5](../../../../../devices/m5stack/src/tab5)
