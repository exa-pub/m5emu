# OV5640

OmniVision camera sensor, DVP, I2C address 0x3C (SCCB).

## For the model

- 5 MP DVP/MIPI sensor, 16-bit register addresses; chip ID 0x300A/0x300B reads 0x56/0x40.
- m5emu: not modelled.

## Datasheets

- [Datasheet (SparkFun copy)](https://cdn.sparkfun.com/datasheets/Sensors/LightImaging/OV5640_datasheet.pdf)
- No official datasheet from the maker linked yet (the copies above are mirrors).

## Reference drivers

- [esp32-camera: sensors/ov5640.c](https://github.com/espressif/esp32-camera/blob/master/sensors/ov5640.c)
- [esp-video-components: sensors/ov5640](https://github.com/espressif/esp-video-components/tree/master/esp_cam_sensor/sensors/ov5640)
- [linux: i2c/ov5640.c](https://github.com/torvalds/linux/blob/master/drivers/media/i2c/ov5640.c)

## Devices using it (6 families, 7 variants)

[waveshare/esp32_s3_cam](../../../../../devices/waveshare/src/esp32_s3_cam), [waveshare/esp32_s3_touch_lcd_3_5](../../../../../devices/waveshare/src/esp32_s3_touch_lcd_3_5), [lilygo/t_cameraplus_s3](../../../../../devices/lilygo/src/t_cameraplus_s3) (option), [spotpear/ball](../../../../../devices/spotpear/src/ball) (option), [spotpear/tv](../../../../../devices/spotpear/src/tv) (option), [waveshare/esp32_s3_audio_board](../../../../../devices/waveshare/src/esp32_s3_audio_board) (option)
