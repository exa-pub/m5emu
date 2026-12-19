# TAS5805M

Texas Instruments stereo class-D amplifier with DSP, I2C + I2S. Default I2C address differs: 0x2E in esp_codec_dev ([tas5805m_dac.h](https://github.com/espressif/esp-adf/blob/dc76461e6e24b021d3d33f51281ed0b5206f7a9b/components/esp_codec_dev/device/include/tas5805m_dac.h#L18), 8-bit 0x5C), 0x2D in ESPHome ([tas58xx](https://github.com/esphome/esphome/blob/e7756d910d1228a6e7b5d4227cc49322ab385fee/esphome/components/tas58xx/audio_dac.py#L70)); the ADR pin selects it, range 0x2C-0x2F unverified.

Modelled in m5emu: [mod.rs](mod.rs).

## For the model

- Paged registers: reg 0x00 selects the page, reg 0x7F the book ([linux tas5805m.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/sound/soc/codecs/tas5805m.c#L35)).
- m5emu: modelled in [mod.rs](mod.rs): books and pages, the book 0 page 0 control registers with the datasheet's reset values, register reset, the device states with the POWER_STATE report, mute, DSP reset, PBTL, serial format, data paths, digital volume, analog gain and the PDN pin.

## Known discrepancies

- State changes take effect at once: no deep-sleep exit sequence and no clock checks; PBTL plays the left path.
- The DSP is a pass-through: the coefficient books (mixer, equaliser, limiter) are stored but do not shape the sound; faults never set; register access auto-increments within a page.

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: none: no proof runs on a device that carries it ([coverage](../../../../../docs/coverage.json)).
- E3: 2 unit tests in this directory; whether their expected values come from the datasheet or from the model is not reviewed yet.
- E3 (robustness): `tests/fuzz.rs` sends it any I2C transaction without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 2 entries under [Known discrepancies](#known-discrepancies).

## Datasheets

- [Datasheet (TI)](https://www.ti.com/lit/ds/symlink/tas5805m.pdf)

## Reference drivers

- [linux tas5805m.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/sound/soc/codecs/tas5805m.c)
- [esp_codec_dev tas5805m.c](https://github.com/espressif/esp-adf/blob/dc76461e6e24b021d3d33f51281ed0b5206f7a9b/components/esp_codec_dev/device/tas5805m/tas5805m.c)
- [ESPHome tas58xx.cpp](https://github.com/esphome/esphome/blob/e7756d910d1228a6e7b5d4227cc49322ab385fee/esphome/components/tas58xx/tas58xx.cpp)

## Devices using it (1 families, 1 variants)

[micimike/nest_mini_drop_in](../../../../../devices/micimike/src/nest_mini_drop_in)
