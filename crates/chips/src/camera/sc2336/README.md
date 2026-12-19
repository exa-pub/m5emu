# SC2336

SmartSens 2 MP camera sensor, MIPI-CSI (esp_cam_sensor also has a DVP mode), SCCB address 0x30 ([esp_cam_sensor sc2336.h](https://github.com/espressif/esp-video-components/blob/76da506371ee468cc1c5ddac674f2ecb4098f158/esp_cam_sensor/sensors/sc2336/include/sc2336.h#L15)).

## For the model

- 16-bit register addresses; chip ID 0x3107/0x3108 reads 0xCB/0x3A ([esp_cam_sensor sc2336_regs.h](https://github.com/espressif/esp-video-components/blob/76da506371ee468cc1c5ddac674f2ecb4098f158/esp_cam_sensor/sensors/sc2336/private_include/sc2336_regs.h#L20)).
- m5emu: modelled in [mod.rs](mod.rs): ID, streaming (0x0100), output size (0x3208..0x320B), RAW8/RAW10 (0x3031), mirror/flip (0x3221), colour bars (0x4501), BGGR RAW pixels. Guesses: the power-on size (1920 × 1080) and that a smaller output is the centre of the array.

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: 1 firmware proof reached it (1 with console checks, 1 with a golden picture) on 1 device, of 3 on devices that carry it ([coverage](../../../../../docs/coverage.json)): transfers of each proof's run that reached the model, recorded by `scripts/regress.py --coverage`.
- E3: 2 unit tests in this directory; whether their expected values come from the datasheet or from the model is not reviewed yet.
- E3 (robustness): `tests/fuzz.rs` sends it any I2C transaction without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 2 guesses marked in the code; none listed under Known discrepancies yet.

## Datasheets

- No official datasheet from the maker linked yet.

## Reference drivers

- [esp_cam_sensor sc2336.c](https://github.com/espressif/esp-video-components/blob/76da506371ee468cc1c5ddac674f2ecb4098f158/esp_cam_sensor/sensors/sc2336/sc2336.c)

## Devices using it (1 families, 1 variants)

[espressif/esp32_p4_function_ev_board](../../../../../devices/espressif/src/esp32_p4_function_ev_board) (option)
