# PCM5122

Texas Instruments stereo DAC with I2C control, I2C + I2S. ESPHome default I2C address 0x4D ([ESPHome](https://github.com/esphome/esphome/blob/e7756d910d1228a6e7b5d4227cc49322ab385fee/esphome/components/pcm5122/audio_dac.py#L87)); range 0x4C-0x4F from ADR pins unverified.

Modelled in m5emu: [mod.rs](mod.rs).

## For the model

- Reg 0x00 selects the page ([ESPHome pcm5122.h](https://github.com/esphome/esphome/blob/e7756d910d1228a6e7b5d4227cc49322ab385fee/esphome/components/pcm5122/pcm5122.h#L12), [linux pcm512x.h](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/sound/soc/codecs/pcm512x.h#L19)).
- Over I2C, bit 7 of the register address enables auto-increment ([linux pcm512x-i2c.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/sound/soc/codecs/pcm512x-i2c.c#L21)).
- m5emu: modelled in [mod.rs](mod.rs): paged registers with the datasheet's reset values, the auto-increment bit of the address byte, register reset, standby and power-down with the power state report, soft mutes, format and word length, data paths, digital volumes, the -6 dB analog gain and the XSMT pin.

## Known discrepancies

- The DAC reaches run at once when neither standby nor power-down is requested; the real chip also needs valid clocks.
- BCK/LRCK output (register 9) counts as master mode; volume linking, PLL, DSP programs and coefficient RAM, auto-mute and GPIOs are stored, not modelled.

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: 1 firmware proof reached it (1 with console checks, 0 with a golden picture) on 1 device, of 1 on devices that carry it ([coverage](../../../../../docs/coverage.json)): transfers of each proof's run that reached the model, recorded by `scripts/regress.py --coverage`.
- E3: 2 unit tests in this directory; whether their expected values come from the datasheet or from the model is not reviewed yet.
- E3 (robustness): `tests/fuzz.rs` sends it any I2C transaction without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 2 entries under [Known discrepancies](#known-discrepancies).

## Datasheets

- [Datasheet (TI)](https://www.ti.com/lit/ds/symlink/pcm5122.pdf)

## Reference drivers

- [linux pcm512x.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/sound/soc/codecs/pcm512x.c)
- [ESPHome pcm5122.cpp](https://github.com/esphome/esphome/blob/e7756d910d1228a6e7b5d4227cc49322ab385fee/esphome/components/pcm5122/pcm5122.cpp)

## Devices using it (1 families, 1 variants)

[futureproofhomes/satellite1](../../../../../devices/futureproofhomes/src/satellite1)
