# OV02C10

OmniVision 2 MP camera sensor (1928 × 1092 readout), RAW10 Bayer over MIPI-CSI with one or two lanes, SCCB address 0x36 ([esp_cam_sensor ov02c10.h, the copy Guition builds its demo with](https://github.com/guitionofficial/P4-series/blob/c2dfeca968a0dc30fbb50c05a740cc91c1d3c43c/JC4880P443C_I_W/JC4880P443C_I_W/1-Demo/idf_examples/ESP-IDF_5.5.4/esp_brookesia_phone/components/esp_cam_sensor/sensors/ov02c10/include/ov02c10.h#L15)).

## For the model

- 16-bit register addresses; chip ID 0x300A..0x300C reads 0x56 0x02 0x43 ([Linux ov02c10.c](https://github.com/torvalds/linux/blob/4dd10fbbeb9c33709edc89916e19c03c780a0751/drivers/media/i2c/ov02c10.c#L21); esp_cam_sensor checks the first two, PID 0x5602).
- Stream 0x0100 bit 0, soft reset 0x0103, window 0x3800..0x380B, ISP offsets 0x3810..0x3813, mirror/flip 0x3820 bits 3/4, test pattern 0x4503 bit 7, lanes 0x3016 (0x12 one, 0x32 two): [Linux ov02c10.c](https://github.com/torvalds/linux/blob/4dd10fbbeb9c33709edc89916e19c03c780a0751/drivers/media/i2c/ov02c10.c#L396-L475), [esp_cam_sensor ov02c10.c](https://github.com/guitionofficial/P4-series/blob/c2dfeca968a0dc30fbb50c05a740cc91c1d3c43c/JC4880P443C_I_W/JC4880P443C_I_W/1-Demo/idf_examples/ESP-IDF_5.5.4/esp_brookesia_phone/components/esp_cam_sensor/sensors/ov02c10/ov02c10.c) and its [1288 × 728 one-lane table](https://github.com/guitionofficial/P4-series/blob/c2dfeca968a0dc30fbb50c05a740cc91c1d3c43c/JC4880P443C_I_W/JC4880P443C_I_W/1-Demo/idf_examples/ESP-IDF_5.5.4/esp_brookesia_phone/components/esp_cam_sensor/sensors/ov02c10/private_include/ov02c10_mipi_1lane_24Minput_1288x728_raw10_30fps.h).
- m5emu: modelled in [mod.rs](mod.rs): ID, soft reset, streaming, readout window and output size, mirror/flip, the Bayer order they and the offsets give (GRBG as Linux sets it up, GBRG with esp_cam_sensor's tables), lanes, colour bars; RAW10 only (no source names a RAW8 switch). Guesses: the power-on window, size and orientation (Linux's mode); that the window is the scene stretched over the 1936 × 1096 array; esp_cam_sensor's own mirror/flip bits (0x3821 bit 1, 0x3820 bit 1) do nothing.

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: 1 firmware proof reached it (1 with console checks, 1 with a golden picture) on 1 device, of 2 on devices that carry it ([coverage](../../../../../docs/coverage.json)): transfers of each proof's run that reached the model, recorded by `scripts/regress.py --coverage`.
- E3: 4 unit tests in this directory; whether their expected values come from the datasheet or from the model is not reviewed yet.
- E3 (robustness): `tests/fuzz.rs` sends it any I2C transaction without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 3 guesses marked in the code; none listed under Known discrepancies yet.

## Datasheets

- No official datasheet from the maker linked yet.

## Reference drivers

- [Linux ov02c10.c](https://github.com/torvalds/linux/blob/4dd10fbbeb9c33709edc89916e19c03c780a0751/drivers/media/i2c/ov02c10.c)
- [esp_cam_sensor ov02c10 (the copy Guition builds its demo with)](https://github.com/guitionofficial/P4-series/tree/c2dfeca968a0dc30fbb50c05a740cc91c1d3c43c/JC4880P443C_I_W/JC4880P443C_I_W/1-Demo/idf_examples/ESP-IDF_5.5.4/esp_brookesia_phone/components/esp_cam_sensor/sensors/ov02c10)

## Devices using it (1 families, 1 variants)

[guition/jc4880p443](../../../../../devices/guition/src/jc4880p443)
