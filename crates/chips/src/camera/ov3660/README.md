# OV3660

OmniVision 3 MP camera sensor, DVP, SCCB address 0x3C ([esp32-camera sensor.h](https://github.com/espressif/esp32-camera/blob/823cf9d4056e47a926a095d9f7a3a250a9ee99cd/driver/include/sensor.h#L66)). Modelled: [mod.rs](mod.rs).

## For the model

- 16-bit register addresses; chip ID 0x300A/0x300B reads 0x36/0x60 ([esp32-camera ov3660.c](https://github.com/espressif/esp32-camera/blob/823cf9d4056e47a926a095d9f7a3a250a9ee99cd/sensors/ov3660.c#L999)).
- m5emu: modelled as a variant of the [OV5640 model](../ov5640/mod.rs), in [mod.rs](mod.rs): esp32-camera drives both through the same registers with the same values; chip ID and pixel array (2080x1548) differ.

## Known discrepancies

- That the OV3660 shares the OV5640's format, window, flip and test-pattern registers is taken from esp32-camera, which programs them identically; no OV3660 datasheet is at hand.
- Power-on values other than the chip ID are guesses: 2048x1536 output, YUYV, QS 12.
- The JPEG compressor is a software encoder (4:2:2) whose quality follows QS by a guessed formula.
- Exposure, gain, white balance and the colour pipeline registers are stored but do not change the picture; SCCB answers without XCLK.

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: 5 firmware proofs reached it (5 with console checks, 0 with a golden picture) on 3 devices, of 5 on devices that carry it ([coverage](../../../../../docs/coverage.json)): transfers of each proof's run that reached the model, recorded by `scripts/regress.py --coverage`.
- E3: 1 unit test in this directory; whether their expected values come from the datasheet or from the model is not reviewed yet.
- E3 (robustness): `tests/fuzz.rs` sends the shared model ([ov5640](../ov5640)) any I2C transaction without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 4 entries under [Known discrepancies](#known-discrepancies).

## Datasheets

- No official datasheet from the maker linked yet.

## Reference drivers

- [esp32-camera ov3660.c](https://github.com/espressif/esp32-camera/blob/823cf9d4056e47a926a095d9f7a3a250a9ee99cd/sensors/ov3660.c)
- [esp_cam_sensor ov3660](https://github.com/espressif/esp-video-components/tree/76da506371ee468cc1c5ddac674f2ecb4098f158/esp_cam_sensor/sensors/ov3660/)

## Devices using it (6 families, 6 variants)

[espressif/esp32_s31_korvo_1](../../../../../devices/espressif/src/esp32_s31_korvo_1), [m5stack/atoms3r_cam_m12_echo_base](../../../../../devices/m5stack/src/atoms3r_cam_m12_echo_base) (option), [dfrobot/esp32_s3_ai_camera](../../../../../devices/dfrobot/src/esp32_s3_ai_camera), [diy/bread_compact_esp32_s3](../../../../../devices/diy/src/bread_compact_esp32_s3) (option), [diy/otto_robot](../../../../../devices/diy/src/otto_robot) (option), [waveshare/esp32_s3_cam](../../../../../devices/waveshare/src/esp32_s3_cam) (option)
