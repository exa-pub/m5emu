# GC0308

GalaxyCore VGA camera sensor, DVP, SCCB address 0x21 ([esp32-camera sensor.h](https://github.com/espressif/esp32-camera/blob/823cf9d4056e47a926a095d9f7a3a250a9ee99cd/driver/include/sensor.h#L73)). Modelled: [mod.rs](mod.rs).

## For the model

- 8-bit registers in pages selected by 0xFE; with page 0 selected reg 0x00 reads chip ID 0x9B ([esp32-camera gc0308.c](https://github.com/espressif/esp32-camera/blob/823cf9d4056e47a926a095d9f7a3a250a9ee99cd/sensors/gc0308.c#L780)).
- m5emu: modelled in [mod.rs](mod.rs): pages, chip ID, soft reset, window, subsampler, output format and enable, mirror, flip, colour bars.

## Known discrepancies

- Power-on values are guesses: VGA window, YUYV (0xA2), output enabled.
- The subsampler is read as kept/N: N from SUBSAMPLE_MODE 0x54, kept positions 0 plus the nibbles of 0x56/0x57; it fits every entry of esp32-camera's table and esp_cam_sensor's 1/2 but is not documented.
- OUTPUT_FMT low nibble 1 is taken as luma only (esp_cam_sensor's 0xB1); 3 as YVYU and 7 as RGB565 little-endian are guesses, other values give YUYV.
- Registers other than 0xFE are paged, 0xF0..0xFD included.
- Exposure, gain, white balance and the colour pipeline registers are stored but do not change the picture; SCCB answers without XCLK.

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: 13 firmware proofs reached it (11 with console checks, 12 with a golden picture) on 8 devices, of 20 on devices that carry it ([coverage](../../../../../docs/coverage.json)): transfers of each proof's run that reached the model, recorded by `scripts/regress.py --coverage`.
- E3: 3 unit tests in this directory; whether their expected values come from the datasheet or from the model is not reviewed yet.
- E3 (robustness): `tests/fuzz.rs` sends it any I2C transaction without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 5 entries under [Known discrepancies](#known-discrepancies).

## Datasheets

- No official datasheet from the maker linked yet.

## Reference drivers

- [esp32-camera gc0308.c](https://github.com/espressif/esp32-camera/blob/823cf9d4056e47a926a095d9f7a3a250a9ee99cd/sensors/gc0308.c)
- [esp_cam_sensor gc0308](https://github.com/espressif/esp-video-components/tree/76da506371ee468cc1c5ddac674f2ecb4098f158/esp_cam_sensor/sensors/gc0308/)

## Devices using it (9 families, 9 variants)

[m5stack/atoms3r_cam_m12_echo_base](../../../../../devices/m5stack/src/atoms3r_cam_m12_echo_base), [m5stack/cores3](../../../../../devices/m5stack/src/cores3), [m5stack/stackchan](../../../../../devices/m5stack/src/stackchan), [alientek/atk_dnesp32s3_box3](../../../../../devices/alientek/src/atk_dnesp32s3_box3), [lckfb/szpi_esp32_s3](../../../../../devices/lckfb/src/szpi_esp32_s3), [rymcu/bigsmart](../../../../../devices/rymcu/src/bigsmart), [spotpear/ball](../../../../../devices/spotpear/src/ball), [spotpear/tv](../../../../../devices/spotpear/src/tv), [waveshare/esp32_s3_cam](../../../../../devices/waveshare/src/esp32_s3_cam) (option)
