# OV2640

OmniVision 2 MP camera sensor with JPEG output, DVP, SCCB address 0x30 ([esp32-camera sensor.h](https://github.com/espressif/esp32-camera/blob/823cf9d4056e47a926a095d9f7a3a250a9ee99cd/driver/include/sensor.h#L64)). Modelled: [mod.rs](mod.rs).

## For the model

- Register banks selected by 0xFF; in the sensor bank (0xFF = 1) PID 0x0A reads 0x26 and VER 0x0B reads 0x42 ([esp32-camera ov2640.c](https://github.com/espressif/esp32-camera/blob/823cf9d4056e47a926a095d9f7a3a250a9ee99cd/sensors/ov2640.c#L548) checks 0x0A only; [linux ov2640.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/media/i2c/ov2640.c#L275) expects 0x2642).
- m5emu: modelled in [mod.rs](mod.rs): both register banks, output size and window, YUV/RGB565/Y8/JPEG with the byte swap, mirror, flip, colour bar, soft reset and sleep; frames come from the board's camera source.

## Known discrepancies

- Power-on values other than the IDs are guesses: UXGA YUYV output, QS 12, REG04 0x28 (esp32-camera's `REG04_DEFAULT`).
- COM7 SRST is taken to reset the DSP bank as well as the sensor bank.
- The colour-bar test pattern is drawn as eight standard bars; the real layout is not documented here.
- The JPEG compressor is a software encoder (4:2:2) whose quality follows QS by a guessed formula (`camera::quality_from_qs`).
- Exposure, gain, white balance and the colour pipeline registers are stored but do not change the picture; SCCB answers without XCLK.

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: 14 firmware proofs reached it (7 with console checks, 13 with a golden picture) on 11 devices, of 17 on devices that carry it ([coverage](../../../../../docs/coverage.json)): transfers of each proof's run that reached the model, recorded by `scripts/regress.py --coverage`.
- E3: 3 unit tests in this directory; whether their expected values come from the datasheet or from the model is not reviewed yet.
- E3 (robustness): `tests/fuzz.rs` sends it any I2C transaction without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 5 entries under [Known discrepancies](#known-discrepancies).

## Datasheets

- No official datasheet from the maker linked yet.

## Reference drivers

- [esp32-camera ov2640.c](https://github.com/espressif/esp32-camera/blob/823cf9d4056e47a926a095d9f7a3a250a9ee99cd/sensors/ov2640.c)
- [esp_cam_sensor ov2640](https://github.com/espressif/esp-video-components/tree/76da506371ee468cc1c5ddac674f2ecb4098f158/esp_cam_sensor/sensors/ov2640/)
- [linux ov2640.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/media/i2c/ov2640.c)

## Devices using it (9 families, 10 variants)

[espressif/sparkbot](../../../../../devices/espressif/src/sparkbot), [espressif/esp32_s3_eye](../../../../../devices/espressif/src/esp32_s3_eye), [alientek/atk_dnesp32s3](../../../../../devices/alientek/src/atk_dnesp32s3), [diy/bread_compact_esp32_s3](../../../../../devices/diy/src/bread_compact_esp32_s3), [kevin/sp_dev](../../../../../devices/kevin/src/sp_dev), [lilygo/t_cameraplus_s3](../../../../../devices/lilygo/src/t_cameraplus_s3), [waveshare/esp32_s3_audio_board](../../../../../devices/waveshare/src/esp32_s3_audio_board), [diy/otto_robot](../../../../../devices/diy/src/otto_robot), [waveshare/esp32_s3_touch_lcd_3_5](../../../../../devices/waveshare/src/esp32_s3_touch_lcd_3_5) (option)
