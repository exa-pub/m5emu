# OV5640

OmniVision 5 MP camera sensor, DVP or MIPI-CSI, SCCB address 0x3C ([esp32-camera sensor.h](https://github.com/espressif/esp32-camera/blob/823cf9d4056e47a926a095d9f7a3a250a9ee99cd/driver/include/sensor.h#L65)). Modelled: [mod.rs](mod.rs).

## For the model

- 16-bit register addresses; chip ID 0x300A/0x300B reads 0x56/0x40 ([esp32-camera ov5640.c](https://github.com/espressif/esp32-camera/blob/823cf9d4056e47a926a095d9f7a3a250a9ee99cd/sensors/ov5640.c#L1076), [linux ov5640.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/media/i2c/ov5640.c#L3837)).
- m5emu: modelled in [mod.rs](mod.rs) (shared with the OV3660 as a variant): chip ID, soft reset and power down, array window, DVP output size, YUV/RGB565/Y8 orders, JPEG, mirror, flip, test patterns, QS.

## Known discrepancies

- Power-on values other than the chip ID are guesses: full-array output 2592x1944, YUYV, QS 12.
- FORMAT_CTRL00 orders other than 0x30/0x3F (YUV) and 0x61/0x6F (RGB565) are guesses (0x31 YVYU, 0x32 UYVY, 0x33 VYUY, other RGB565 big-endian).
- Scaling, binning, subsampling and the ISP offsets do not change the picture beyond the window and the output size; the autofocus MCU is not modelled.
- The JPEG compressor is a software encoder (4:2:2) whose quality follows QS by a guessed formula.
- Exposure, gain, white balance and the colour pipeline registers are stored but do not change the picture; SCCB answers without XCLK.

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: 12 firmware proofs reached it (7 with console checks, 10 with a golden picture) on 8 devices, of 12 on devices that carry it ([coverage](../../../../../docs/coverage.json)): transfers of each proof's run that reached the model, recorded by `scripts/regress.py --coverage`.
- E3: 3 unit tests in this directory; whether their expected values come from the datasheet or from the model is not reviewed yet.
- E3 (robustness): `tests/fuzz.rs` sends it any I2C transaction without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 5 entries under [Known discrepancies](#known-discrepancies).

## Datasheets

- [Datasheet (SparkFun copy)](https://cdn.sparkfun.com/datasheets/Sensors/LightImaging/OV5640_datasheet.pdf)
- No official datasheet from the maker linked yet (the copies above are mirrors).

## Reference drivers

- [esp32-camera ov5640.c](https://github.com/espressif/esp32-camera/blob/823cf9d4056e47a926a095d9f7a3a250a9ee99cd/sensors/ov5640.c)
- [esp_cam_sensor ov5640](https://github.com/espressif/esp-video-components/tree/76da506371ee468cc1c5ddac674f2ecb4098f158/esp_cam_sensor/sensors/ov5640/)
- [linux ov5640.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/media/i2c/ov5640.c)

## Devices using it (6 families, 7 variants)

[waveshare/esp32_s3_cam](../../../../../devices/waveshare/src/esp32_s3_cam), [waveshare/esp32_s3_touch_lcd_3_5](../../../../../devices/waveshare/src/esp32_s3_touch_lcd_3_5), [lilygo/t_cameraplus_s3](../../../../../devices/lilygo/src/t_cameraplus_s3) (option), [spotpear/ball](../../../../../devices/spotpear/src/ball) (option), [spotpear/tv](../../../../../devices/spotpear/src/tv) (option), [waveshare/esp32_s3_audio_board](../../../../../devices/waveshare/src/esp32_s3_audio_board) (option)
