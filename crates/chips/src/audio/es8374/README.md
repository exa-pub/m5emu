# ES8374

Everest Semiconductor codec, I2C + I2S. I2C address 0x10 ([esp_codec_dev es8374_codec.h](https://github.com/espressif/esp-adf/blob/dc76461e6e24b021d3d33f51281ed0b5206f7a9b/components/esp_codec_dev/device/include/es8374_codec.h#L17), 8-bit
0x20; its alternative 0x21 is odd in 8-bit form, likely a typo).

Modelled in m5emu: [mod.rs](mod.rs).

## For the model

- Has an on-chip class-D speaker driver: the driver sets its divider in reg 0x08 ([esp_codec_dev
  es8374.c](https://github.com/espressif/esp-adf/blob/dc76461e6e24b021d3d33f51281ed0b5206f7a9b/components/esp_codec_dev/device/es8374/es8374.c#L444)). Mono or stereo: unverified.
- m5emu: modelled in [mod.rs](mod.rs) from the esp_codec_dev driver (no datasheet): the speaker
  playback path (start bit, DAC power, class D, speaker mixer and mute, DAC volume and mute) and the
  capture path (ADC and input power, PGA, ADC volume).

## Known discrepancies

- Every register resets to 0; there is no chip ID; the speaker plays the left slot and the ADC fills
  both slots.
- A path is on while reg 0x00 bit 7 is set: the driver's disable writes 0x7F and its enable does not
  write 0x80 again, so a second enable stays silent here.
- The full-scale input is taken as 1 V rms (the datasheet leaves the field empty).
- The mono line out (0x1A), the PLL, the ALC and the D2SE PGA are stored, not modelled; register
  access auto-increments.

## Correctness

[Evidence](../../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (other bullets are kept):

- E4: 1 proof reached it (1 with console checks, 1 with a golden picture) on 1 device, of 1 on devices that carry it ([coverage](../../../../../docs/coverage.json)).
- E3: 1 unit test here; not reviewed whether their expected values come from the datasheet or from the model.
- E3 (robustness): `tests/fuzz.rs` sends it any I2C transaction without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 3 entries under [Known discrepancies](#known-discrepancies).
- E5 ([driver oracle](../../../../../tests/driver-oracle/README.md), nightly): esp_codec_dev sets
  volume and microphone gain in decibels, mute, word length and power.

## Datasheets

- No datasheet from the maker is linked.

## Reference drivers

- [esp_codec_dev es8374.c](https://github.com/espressif/esp-adf/blob/dc76461e6e24b021d3d33f51281ed0b5206f7a9b/components/esp_codec_dev/device/es8374/es8374.c)
