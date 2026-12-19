# SC101IOT

SmartSens 1 MP camera sensor, DVP, SCCB address 0x68 ([esp32-camera sensor.h](https://github.com/espressif/esp32-camera/blob/823cf9d4056e47a926a095d9f7a3a250a9ee99cd/driver/include/sensor.h#L76)). Modelled: [mod.rs](mod.rs).

## For the model

- Chip ID 0xF7/0xF8 reads 0xDA/0x4A ([esp32-camera sc101iot.c](https://github.com/espressif/esp32-camera/blob/823cf9d4056e47a926a095d9f7a3a250a9ee99cd/sensors/sc101iot.c#L38)).
- m5emu: modelled in [mod.rs](mod.rs): paged addressing through 0xF0, sensor ID, output window, mirror, flip, colour bar; YUYV output.

## Known discrepancies

- 0xF0..0xFF are taken to answer on every page.
- Power-on values are guesses: the full 1280x720 window as the default table writes it.
- Exposure, gain, white balance and the colour pipeline registers are stored but do not change the picture; SCCB answers without XCLK.

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: none: no proof runs on a device that carries it ([coverage](../../../../../docs/coverage.json)).
- E3: 1 unit test in this directory; whether their expected values come from the datasheet or from the model is not reviewed yet.
- E3 (robustness): `tests/fuzz.rs` sends it any I2C transaction without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 3 entries under [Known discrepancies](#known-discrepancies).

## Datasheets

- No official datasheet from the maker linked yet.

## Reference drivers

- [esp32-camera sc101iot.c](https://github.com/espressif/esp32-camera/blob/823cf9d4056e47a926a095d9f7a3a250a9ee99cd/sensors/sc101iot.c)
- [esp_cam_sensor sc101iot](https://github.com/espressif/esp-video-components/tree/76da506371ee468cc1c5ddac674f2ecb4098f158/esp_cam_sensor/sensors/sc101iot/)

## Devices using it (2 families, 2 variants)

[espressif/esp32_s31_korvo_1](../../../../../devices/espressif/src/esp32_s31_korvo_1) (option), [espressif/esp_mosaico](../../../../../devices/espressif/src/esp_mosaico) (option)
