# ES8156

Everest Semiconductor stereo DAC, I2C + I2S. I2C address 0x08 ([ESPHome](https://github.com/esphome/esphome/blob/e7756d910d1228a6e7b5d4227cc49322ab385fee/esphome/components/es8156/audio_dac.py#L23); esp_codec_dev 8-bit 0x10).

Modelled in m5emu: [mod.rs](mod.rs).

## For the model

- Chip ID registers 0xFD/0xFE and version 0xFF ([esp_codec_dev es8156_reg.h](https://github.com/espressif/esp-adf/blob/dc76461e6e24b021d3d33f51281ed0b5206f7a9b/components/esp_codec_dev/device/es8156/es8156_reg.h#L68)); the values are not in the drivers checked (unverified).
- m5emu: modelled in [mod.rs](mod.rs) from the reference drivers (only the product brief, without a register map, was available): the playback path from the state machine, clock, analog power, channel cross, mute and volume registers.

## Known discrepancies

- Every register resets to 0 and the chip ID reads 0: its value is in no source checked.
- 0x25 counts as up when VMIDSEL (bits 5:4) is not 0 and bits 7 and 0 are clear; the clocks run when 0x08 is not 0; 0x11 bits 1:0 select the format as on the ES8311 and the word length stays 24 bits; either mute bit of 0x13 mutes both channels; register access auto-increments.

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: 2 firmware proofs reached it (1 with console checks, 2 with a golden picture) on 1 device, of 2 on devices that carry it ([coverage](../../../../../docs/coverage.json)): transfers of each proof's run that reached the model, recorded by `scripts/regress.py --coverage`.
- E3: 2 unit tests in this directory; whether their expected values come from the datasheet or from the model is not reviewed yet.
- E3 (robustness): `tests/fuzz.rs` sends it any I2C transaction without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 2 entries under [Known discrepancies](#known-discrepancies).

## Datasheets

- [Product brief (Everest)](http://www.everest-semi.com/pdf/ES8156%20PB.pdf)

## Reference drivers

- [esp_codec_dev es8156.c](https://github.com/espressif/esp-adf/blob/dc76461e6e24b021d3d33f51281ed0b5206f7a9b/components/esp_codec_dev/device/es8156/es8156.c)
- [ESPHome es8156.cpp](https://github.com/esphome/esphome/blob/e7756d910d1228a6e7b5d4227cc49322ab385fee/esphome/components/es8156/es8156.cpp)

## Devices using it (1 families, 1 variants)

[espressif/esp32_s3_box_lite](../../../../../devices/espressif/src/esp32_s3_box_lite)
