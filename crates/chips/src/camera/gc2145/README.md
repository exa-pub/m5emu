# GC2145

GalaxyCore 2 MP camera sensor, DVP, SCCB address 0x3C ([esp32-camera sensor.h](https://github.com/espressif/esp32-camera/blob/823cf9d4056e47a926a095d9f7a3a250a9ee99cd/driver/include/sensor.h#L71)).

## For the model

- Chip ID 0xF0/0xF1 reads 0x21/0x45 ([esp32-camera gc2145_regs.h](https://github.com/espressif/esp32-camera/blob/823cf9d4056e47a926a095d9f7a3a250a9ee99cd/sensors/private_include/gc2145_regs.h#L7), [esp32-camera gc2145.c](https://github.com/espressif/esp32-camera/blob/823cf9d4056e47a926a095d9f7a3a250a9ee99cd/sensors/gc2145.c#L417)).
- m5emu: not modelled.

## Datasheets

- No official datasheet from the maker linked yet.

## Reference drivers

- [esp32-camera gc2145.c](https://github.com/espressif/esp32-camera/blob/823cf9d4056e47a926a095d9f7a3a250a9ee99cd/sensors/gc2145.c)
- [esp_cam_sensor gc2145](https://github.com/espressif/esp-video-components/tree/76da506371ee468cc1c5ddac674f2ecb4098f158/esp_cam_sensor/sensors/gc2145/)
- [linux gc2145.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/media/i2c/gc2145.c)

## Devices using it (4 families, 4 variants)

[dfrobot/unihiker_k10](../../../../../devices/dfrobot/src/unihiker_k10), [dfrobot/esp32_s3_ai_camera](../../../../../devices/dfrobot/src/esp32_s3_ai_camera) (option), [diy/otto_robot](../../../../../devices/diy/src/otto_robot) (option), [waveshare/esp32_s3_cam](../../../../../devices/waveshare/src/esp32_s3_cam) (option)
