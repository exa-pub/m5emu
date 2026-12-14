# GC0308

GalaxyCore VGA camera sensor, DVP, SCCB address 0x21 ([esp32-camera sensor.h](https://github.com/espressif/esp32-camera/blob/823cf9d4056e47a926a095d9f7a3a250a9ee99cd/driver/include/sensor.h#L73)).

## For the model

- 8-bit registers in pages selected by 0xFE; with page 0 selected reg 0x00 reads chip ID 0x9B ([esp32-camera gc0308.c](https://github.com/espressif/esp32-camera/blob/823cf9d4056e47a926a095d9f7a3a250a9ee99cd/sensors/gc0308.c#L780)).
- m5emu: not modelled.

## Datasheets

- No official datasheet from the maker linked yet.

## Reference drivers

- [esp32-camera gc0308.c](https://github.com/espressif/esp32-camera/blob/823cf9d4056e47a926a095d9f7a3a250a9ee99cd/sensors/gc0308.c)
- [esp_cam_sensor gc0308](https://github.com/espressif/esp-video-components/tree/76da506371ee468cc1c5ddac674f2ecb4098f158/esp_cam_sensor/sensors/gc0308/)

## Devices using it (9 families, 9 variants)

[m5stack/atoms3r_cam_m12_echo_base](../../../../../devices/m5stack/src/atoms3r_cam_m12_echo_base), [m5stack/cores3](../../../../../devices/m5stack/src/cores3), [m5stack/stackchan](../../../../../devices/m5stack/src/stackchan), [alientek/atk_dnesp32s3_box3](../../../../../devices/alientek/src/atk_dnesp32s3_box3), [lckfb/szpi_esp32_s3](../../../../../devices/lckfb/src/szpi_esp32_s3), [rymcu/bigsmart](../../../../../devices/rymcu/src/bigsmart), [spotpear/ball](../../../../../devices/spotpear/src/ball), [spotpear/tv](../../../../../devices/spotpear/src/tv), [waveshare/esp32_s3_cam](../../../../../devices/waveshare/src/esp32_s3_cam) (option)
