# OV2640

OmniVision 2 MP camera sensor with JPEG output, DVP, SCCB address 0x30 ([esp32-camera sensor.h](https://github.com/espressif/esp32-camera/blob/823cf9d4056e47a926a095d9f7a3a250a9ee99cd/driver/include/sensor.h#L64)).
Modelled: [mod.rs](mod.rs).

## For the model

- Register banks selected by 0xFF; in the sensor bank (0xFF = 1) PID 0x0A reads 0x26 and VER 0x0B
  reads 0x42 ([esp32-camera ov2640.c](https://github.com/espressif/esp32-camera/blob/823cf9d4056e47a926a095d9f7a3a250a9ee99cd/sensors/ov2640.c#L548) checks 0x0A only; [linux ov2640.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/media/i2c/ov2640.c#L275) expects 0x2642).
- m5emu: modelled in [mod.rs](mod.rs): both register banks, output size and window,
  YUV/RGB565/Y8/JPEG with the byte swap, mirror, flip, colour bar, soft reset and sleep; frames come
  from the board's camera source.

## Known discrepancies

- Power-on values other than the IDs are guesses: UXGA YUYV output, QS 12, REG04 0x28
  (esp32-camera's `REG04_DEFAULT`).
- COM7 SRST is taken to reset the DSP bank as well as the sensor bank.
- The colour-bar test pattern is drawn as eight standard bars; the real layout is not documented
  here.
- The JPEG compressor is a software encoder (4:2:2) whose quality follows QS by a guessed formula
  (`camera::quality_from_qs`).
- Exposure, gain, white balance and the colour pipeline registers are stored but do not change the
  picture; SCCB answers without XCLK.

## Correctness

[Evidence](../../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (other bullets are kept):

- E4: 14 proofs reached it (10 with console checks, 13 with a golden picture) on 11 devices, of 17 on devices that carry it ([coverage](../../../../../docs/coverage.json)).
- E3: 3 unit tests here; not reviewed whether their expected values come from the datasheet or from the model.
- E3 (robustness): `tests/fuzz.rs` sends it any I2C transaction without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 5 entries under [Known discrepancies](#known-discrepancies).

## Datasheets

- No datasheet from the maker is linked.

## Reference drivers

- [esp32-camera ov2640.c](https://github.com/espressif/esp32-camera/blob/823cf9d4056e47a926a095d9f7a3a250a9ee99cd/sensors/ov2640.c)
- [esp_cam_sensor ov2640](https://github.com/espressif/esp-video-components/tree/76da506371ee468cc1c5ddac674f2ecb4098f158/esp_cam_sensor/sensors/ov2640/)
- [linux ov2640.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/media/i2c/ov2640.c)
