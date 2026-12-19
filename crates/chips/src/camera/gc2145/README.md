# GC2145

GalaxyCore 2 MP camera sensor, DVP, SCCB address 0x3C ([esp32-camera sensor.h](https://github.com/espressif/esp32-camera/blob/823cf9d4056e47a926a095d9f7a3a250a9ee99cd/driver/include/sensor.h#L71)). Modelled: [mod.rs](mod.rs).

## For the model

- Chip ID 0xF0/0xF1 reads 0x21/0x45 ([esp32-camera gc2145_regs.h](https://github.com/espressif/esp32-camera/blob/823cf9d4056e47a926a095d9f7a3a250a9ee99cd/sensors/private_include/gc2145_regs.h#L7), [esp32-camera gc2145.c](https://github.com/espressif/esp32-camera/blob/823cf9d4056e47a926a095d9f7a3a250a9ee99cd/sensors/gc2145.c#L417)).
- m5emu: modelled in [mod.rs](mod.rs): pages and common registers, chip ID, soft reset, pad enable, window, subsampler, output window, formats with the RGB565 byte swap, mirror, flip, test patterns.

## Known discrepancies

- Power-on values are guesses: UXGA, YUYV, pads (0xF2) off until a driver turns them on.
- The subsampler is read as for the GC0308 (kept/N from 0x99 and 0x9B/0x9C).
- OUTPUT_FMT values other than 0, 1, 2, 3, 6 and 0x17 give YUYV; the colour-pattern test mode is drawn as eight bars.
- Exposure, gain, white balance and the colour pipeline registers are stored but do not change the picture; SCCB answers without XCLK.

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: 2 firmware proofs reached it (1 with console checks, 2 with a golden picture) on 2 devices, of 2 on devices that carry it ([coverage](../../../../../docs/coverage.json)): transfers of each proof's run that reached the model, recorded by `scripts/regress.py --coverage`.
- E3: 2 unit tests in this directory; whether their expected values come from the datasheet or from the model is not reviewed yet.
- E3 (robustness): `tests/fuzz.rs` sends it any I2C transaction without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 4 entries under [Known discrepancies](#known-discrepancies).

## Datasheets

- No official datasheet from the maker linked yet.

## Reference drivers

- [esp32-camera gc2145.c](https://github.com/espressif/esp32-camera/blob/823cf9d4056e47a926a095d9f7a3a250a9ee99cd/sensors/gc2145.c)
- [esp_cam_sensor gc2145](https://github.com/espressif/esp-video-components/tree/76da506371ee468cc1c5ddac674f2ecb4098f158/esp_cam_sensor/sensors/gc2145/)
- [linux gc2145.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/media/i2c/gc2145.c)

## Devices using it (4 families, 4 variants)

[dfrobot/unihiker_k10](../../../../../devices/dfrobot/src/unihiker_k10), [dfrobot/esp32_s3_ai_camera](../../../../../devices/dfrobot/src/esp32_s3_ai_camera) (option), [diy/otto_robot](../../../../../devices/diy/src/otto_robot) (option), [waveshare/esp32_s3_cam](../../../../../devices/waveshare/src/esp32_s3_cam) (option)
