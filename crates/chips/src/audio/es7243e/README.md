# ES7243E

Everest Semiconductor stereo audio ADC, I2C + I2S. I2C address 0x10 by default ([ESPHome](https://github.com/esphome/esphome/blob/e7756d910d1228a6e7b5d4227cc49322ab385fee/esphome/components/es7243e/audio_adc.py#L26); esp_codec_dev 8-bit 0x20); SenseCAP Watcher wires it at 0x14 ([xiaozhi config.h](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/boards/sensecap-watcher/config.h#L48)).

Modelled in m5emu: [mod.rs](mod.rs).

## For the model

- Chip ID: 0xFD reads 0x7A, 0xFE reads 0x43 ([ESPHome es7243e_const.h](https://github.com/esphome/esphome/blob/e7756d910d1228a6e7b5d4227cc49322ab385fee/esphome/components/es7243e/es7243e_const.h#L48)).
- m5emu: modelled in [mod.rs](mod.rs) from the reference drivers (no datasheet): chip ID and version, the register file, and the capture path from the clock, power-down, VMID, serial-port, volume and PGA registers.

## Known discrepancies

- Without a datasheet, every register resets to 0 except the ID; the bit layout of 0x00, 0x01, 0x0B and 0x0E is taken from the ES8311 of the same family (state machine on, clock enables, mutes/LRP/word length/format, 0.5 dB volume steps at 0 dB = 0xBF).
- A path is on when 0x16 has no power-down bit set and VMIDSEL is not 0; 0xFA bit 0 restores the defaults; register access auto-increments.

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: 6 firmware proofs reached it (4 with console checks, 6 with a golden picture) on 3 devices, of 6 on devices that carry it ([coverage](../../../../../docs/coverage.json)): transfers of each proof's run that reached the model, recorded by `scripts/regress.py --coverage`.
- E3: 2 unit tests in this directory; whether their expected values come from the datasheet or from the model is not reviewed yet.
- E3 (robustness): `tests/fuzz.rs` sends it any I2C transaction without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 2 entries under [Known discrepancies](#known-discrepancies).

## Datasheets

- No official datasheet from the maker linked yet.

## Reference drivers

- [esp_codec_dev es7243e.c](https://github.com/espressif/esp-adf/blob/dc76461e6e24b021d3d33f51281ed0b5206f7a9b/components/esp_codec_dev/device/es7243e/es7243e.c)
- [ESPHome es7243e.cpp](https://github.com/esphome/esphome/blob/e7756d910d1228a6e7b5d4227cc49322ab385fee/esphome/components/es7243e/es7243e.cpp)

## Devices using it (3 families, 3 variants)

[espressif/esp32_s3_box_lite](../../../../../devices/espressif/src/esp32_s3_box_lite), [dfrobot/unihiker_k10](../../../../../devices/dfrobot/src/unihiker_k10), [seeed/sensecap_watcher](../../../../../devices/seeed/src/sensecap_watcher)
