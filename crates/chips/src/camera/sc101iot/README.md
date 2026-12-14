# SC101IOT

SmartSens 1 MP camera sensor, DVP, SCCB address 0x68 ([esp32-camera sensor.h](https://github.com/espressif/esp32-camera/blob/823cf9d4056e47a926a095d9f7a3a250a9ee99cd/driver/include/sensor.h#L76)).

## For the model

- Chip ID 0xF7/0xF8 reads 0xDA/0x4A ([esp32-camera sc101iot.c](https://github.com/espressif/esp32-camera/blob/823cf9d4056e47a926a095d9f7a3a250a9ee99cd/sensors/sc101iot.c#L38)).
- m5emu: not modelled.

## Datasheets

- No official datasheet from the maker linked yet.

## Reference drivers

- [esp32-camera sc101iot.c](https://github.com/espressif/esp32-camera/blob/823cf9d4056e47a926a095d9f7a3a250a9ee99cd/sensors/sc101iot.c)
- [esp_cam_sensor sc101iot](https://github.com/espressif/esp-video-components/tree/76da506371ee468cc1c5ddac674f2ecb4098f158/esp_cam_sensor/sensors/sc101iot/)

## Devices using it (2 families, 2 variants)

[espressif/esp32_s31_korvo_1](../../../../../devices/espressif/src/esp32_s31_korvo_1) (option), [espressif/esp_mosaico](../../../../../devices/espressif/src/esp_mosaico) (option)
