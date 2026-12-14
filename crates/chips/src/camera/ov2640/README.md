# OV2640

OmniVision camera sensor, DVP, I2C address 0x30 (SCCB).

## For the model

- 2 MP DVP sensor with JPEG output; register banks selected by 0xFF; PID 0x0A/0x0B reads 0x26/0x42.
- m5emu: not modelled.

## Datasheets

- No official datasheet from the maker linked yet.

## Reference drivers

- [esp32-camera: sensors/ov2640.c](https://github.com/espressif/esp32-camera/blob/master/sensors/ov2640.c)
- [esp-video-components: sensors/ov2640](https://github.com/espressif/esp-video-components/tree/master/esp_cam_sensor/sensors/ov2640)
- [linux: i2c/ov2640.c](https://github.com/torvalds/linux/blob/master/drivers/media/i2c/ov2640.c)

## Devices using it (9 families, 10 variants)

[espressif/sparkbot](../../../../../devices/espressif/src/sparkbot), [espressif/esp32_s3_eye](../../../../../devices/espressif/src/esp32_s3_eye), [alientek/atk_dnesp32s3](../../../../../devices/alientek/src/atk_dnesp32s3), [diy/bread_compact_esp32_s3](../../../../../devices/diy/src/bread_compact_esp32_s3), [kevin/sp_dev](../../../../../devices/kevin/src/sp_dev), [lilygo/t_cameraplus_s3](../../../../../devices/lilygo/src/t_cameraplus_s3), [waveshare/esp32_s3_audio_board](../../../../../devices/waveshare/src/esp32_s3_audio_board), [diy/otto_robot](../../../../../devices/diy/src/otto_robot), [waveshare/esp32_s3_touch_lcd_3_5](../../../../../devices/waveshare/src/esp32_s3_touch_lcd_3_5) (option)
