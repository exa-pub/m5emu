# OV3660

OmniVision 3 MP camera sensor, DVP, SCCB address 0x3C ([esp32-camera sensor.h](https://github.com/espressif/esp32-camera/blob/823cf9d4056e47a926a095d9f7a3a250a9ee99cd/driver/include/sensor.h#L66)).

## For the model

- 16-bit register addresses; chip ID 0x300A/0x300B reads 0x36/0x60 ([esp32-camera ov3660.c](https://github.com/espressif/esp32-camera/blob/823cf9d4056e47a926a095d9f7a3a250a9ee99cd/sensors/ov3660.c#L999)).
- m5emu: not modelled.

## Datasheets

- No official datasheet from the maker linked yet.

## Reference drivers

- [esp32-camera ov3660.c](https://github.com/espressif/esp32-camera/blob/823cf9d4056e47a926a095d9f7a3a250a9ee99cd/sensors/ov3660.c)
- [esp_cam_sensor ov3660](https://github.com/espressif/esp-video-components/tree/76da506371ee468cc1c5ddac674f2ecb4098f158/esp_cam_sensor/sensors/ov3660/)

## Devices using it (6 families, 6 variants)

[espressif/esp32_s31_korvo_1](../../../../../devices/espressif/src/esp32_s31_korvo_1), [m5stack/atoms3r_cam_m12_echo_base](../../../../../devices/m5stack/src/atoms3r_cam_m12_echo_base) (option), [dfrobot/esp32_s3_ai_camera](../../../../../devices/dfrobot/src/esp32_s3_ai_camera), [diy/bread_compact_esp32_s3](../../../../../devices/diy/src/bread_compact_esp32_s3) (option), [diy/otto_robot](../../../../../devices/diy/src/otto_robot) (option), [waveshare/esp32_s3_cam](../../../../../devices/waveshare/src/esp32_s3_cam) (option)
