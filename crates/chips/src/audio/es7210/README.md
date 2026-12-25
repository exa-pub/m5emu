# ES7210

Everest Semiconductor four-channel audio ADC, I2C + I2S/TDM. I2C address 0x40-0x43 from AD0/AD1
([esp-bsp es7210.h](https://github.com/espressif/esp-bsp/blob/850ee485e9b03c32bc2a2bbc433dbfe98c132a6d/components/es7210/include/es7210.h#L35); esp_codec_dev uses the 8-bit form 0x80).

## For the model

- With three or more mics enabled the driver switches the output to TDM (reg 0x12 = 0x02), otherwise
  I2S (0x00) ([esp_codec_dev es7210.c](https://github.com/espressif/esp-adf/blob/dc76461e6e24b021d3d33f51281ed0b5206f7a9b/components/esp_codec_dev/device/es7210/es7210.c#L230)).
- TDM slot order is MIC1, MIC3, MIC2, MIC4, unlike the gain masks which use MIC numbers ([xiaozhi
  box_audio_codec.cc](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/audio/codecs/box_audio_codec.cc#L214)).
- On esp-box style boards one input carries the codec output as the echo reference; which one
  (MIC3?) is unverified.
- Chip-ID registers: none of the drivers checked reads one (unverified).
- m5emu: modelled in [mod.rs](mod.rs); what it does and what is a guess is at its top.

## Known discrepancies

- The microphones come through at the gain firmware programs, from the level of
  [audio/air.rs](../air.rs); an input wired to the speaker, at a guessed level. The reset values are
  guesses.

## Correctness

[Evidence](../../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (other bullets are kept):

- E4: 145 proofs reached it (144 with console checks, 136 with a golden picture) on 74 devices, of 179 on devices that carry it ([coverage](../../../../../docs/coverage.json)).
- E3: 4 unit tests here; not reviewed whether their expected values come from the datasheet or from the model.
- E3 (robustness): `tests/fuzz.rs` sends it any I2C transaction without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 1 entry under [Known discrepancies](#known-discrepancies).
- E5 ([driver oracle](../../../../../tests/driver-oracle/README.md), nightly): esp_codec_dev
  selects microphones, their gains in decibels and the TDM frame.

## Datasheets

- [Product brief (Everest)](http://www.everest-semi.com/pdf/ES7210%20PB.pdf)
- [Datasheet rev 21 (Waveshare copy)](https://files.waveshare.com/wiki/common/ES7210_DS.pdf)
- [ES7210-datasheet.pdf](https://files.waveshare.com/wiki/common/ES7210-datasheet.pdf) (files.waveshare.com copy)
- [ES7210.PDF](https://m5stack.oss-cn-shenzhen.aliyuncs.com/resource/docs/datasheet/core/K128%20CoreS3/ES7210.PDF) (m5stack.oss-cn-shenzhen.aliyuncs.com copy)

## Reference drivers

- [esp_codec_dev es7210.c](https://github.com/espressif/esp-adf/blob/dc76461e6e24b021d3d33f51281ed0b5206f7a9b/components/esp_codec_dev/device/es7210/es7210.c)
- [esp-bsp es7210.c](https://github.com/espressif/esp-bsp/blob/850ee485e9b03c32bc2a2bbc433dbfe98c132a6d/components/es7210/es7210.c)
- [ESPHome es7210.cpp](https://github.com/esphome/esphome/blob/e7756d910d1228a6e7b5d4227cc49322ab385fee/esphome/components/es7210/es7210.cpp)
