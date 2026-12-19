# ES8389

Everest Semiconductor stereo codec, I2C + I2S. I2C address 0x10 ([esp_codec_dev es8389_codec.h](https://github.com/espressif/esp-adf/blob/dc76461e6e24b021d3d33f51281ed0b5206f7a9b/components/esp_codec_dev/device/include/es8389_codec.h#L19), 8-bit 0x20).

Modelled in m5emu: [mod.rs](mod.rs).

## For the model

- Chip ID registers 0xFD/0xFE ([linux es8389.h](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/sound/soc/codecs/es8389.h#L101), [esp_codec_dev es8389_reg.h](https://github.com/espressif/esp-adf/blob/dc76461e6e24b021d3d33f51281ed0b5206f7a9b/components/esp_codec_dev/device/es8389/es8389_reg.h#L139)); values unverified.
- m5emu: modelled in [mod.rs](mod.rs): the datasheet's register defaults, chip ID 0x83 0x89, RST_REGS, the state machine report (0xF1), and both paths decoded from reset and clock bits, analog enables, serial ports, mutes, cross-routing, volumes and PGAs.

## Known discrepancies

- Reg 0x00 resets to 0xFE as the datasheet says; the Linux driver takes 0xFF there (on resume) as a chip that lost power.
- PGA codes 4 and 5 (not allowed) are taken as 9.5 dB; 0xFF (version) reads 0; register access auto-increments; the state machine reaches normal at once.
- ALC, the ADC-DAC mixers, the echo reference esp_codec_dev selects through 0xF0 and the TDM slot layout are not modelled.

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: 5 firmware proofs reached it (4 with console checks, 5 with a golden picture) on 3 devices, of 5 on devices that carry it ([coverage](../../../../../docs/coverage.json)): transfers of each proof's run that reached the model, recorded by `scripts/regress.py --coverage`.
- E3: 3 unit tests in this directory; whether their expected values come from the datasheet or from the model is not reviewed yet.
- E3 (robustness): `tests/fuzz.rs` sends it any I2C transaction without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 3 entries under [Known discrepancies](#known-discrepancies).

## Datasheets

- [Product brief (Everest)](http://www.everest-semi.com/pdf/ES8389%20PB.pdf)
- [ES8389_DS.pdf](https://files.waveshare.com/wiki/common/ES8389_DS.pdf) (files.waveshare.com copy, from the research)

## Reference drivers

- [esp_codec_dev es8389.c](https://github.com/espressif/esp-adf/blob/dc76461e6e24b021d3d33f51281ed0b5206f7a9b/components/esp_codec_dev/device/es8389/es8389.c)
- [linux es8389.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/sound/soc/codecs/es8389.c)
- [xiaozhi-esp32 es8389_audio_codec.cc](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/audio/codecs/es8389_audio_codec.cc)

## Devices using it (3 families, 3 variants)

[espressif/esp32_s31_korvo_1](../../../../../devices/espressif/src/esp32_s31_korvo_1), [alientek/atk_dnesp32s3_box2](../../../../../devices/alientek/src/atk_dnesp32s3_box2), [waveshare/esp32_s3_touch_lcd_7c](../../../../../devices/waveshare/src/esp32_s3_touch_lcd_7c)
