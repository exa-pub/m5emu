# ES8311

Everest Semiconductor mono codec (ADC + DAC), I2C + I2S. I2C address 0x18 with CE low, 0x19 with CE high ([esp-bsp es8311.h](https://github.com/espressif/esp-bsp/blob/850ee485e9b03c32bc2a2bbc433dbfe98c132a6d/components/es8311/include/es8311.h#L19); esp_codec_dev uses the 8-bit form 0x30).

Modelled in m5emu: [mod.rs](mod.rs).

## For the model

- Chip ID: 0xFD reads 0x83 and 0xFE reads 0x11 ([linux es8311.h](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/sound/soc/codecs/es8311.h#L156), comment only; no driver checked compares them at probe). 0xFF is the version register ([esp_codec_dev es8311_reg.h](https://github.com/espressif/esp-adf/blob/dc76461e6e24b021d3d33f51281ed0b5206f7a9b/components/esp_codec_dev/device/es8311/es8311_reg.h#L77)).
- Reg 0x01 bit 7 picks the internal master clock: MCLK pin (0) or SCLK/BCLK (1), so it runs without MCLK ([esp_codec_dev es8311.c](https://github.com/espressif/esp-adf/blob/dc76461e6e24b021d3d33f51281ed0b5206f7a9b/components/esp_codec_dev/device/es8311/es8311.c#L274)).
- On boards with an ES7210 the DAC output is often fed back into an ES7210 input as the echo reference ([xiaozhi box_audio_codec.cc](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/audio/codecs/box_audio_codec.cc#L15)); which input is board wiring.
- m5emu: modelled in [mod.rs](mod.rs): the register file of the datasheet (rev 10.0, Waveshare copy) with its defaults and chip ID, and the playback and capture paths decoded from it (power-down and clock bits, mutes, DAC volume, PGA, ADC scale and volume, ADCDAT_SEL echo reference, serial-port format).


## Known discrepancies

- Register 0x01 resets to 0x00 as the datasheet's header says, although its bit table marks ANACLKADC_ON and ANACLKDAC_ON on by default.
- Register reads and writes auto-increment the address (the datasheet shows only single-byte transfers).
- The state-machine flag 0xFC reads S0; ALC, DRC, the equalisers, the ADC-to-DAC loopback and the power-up sequencing delays are not modelled: a path is on as soon as its bits say so.
- Playing and recording at once, the chip hears its own playback through its internal loopback,
  frame for frame, through the input's gain.

## Correctness

[Evidence](../../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (other bullets are kept):

- E4: 247 proofs reached it (167 with console checks, 230 with a golden picture) on 143 devices, of 295 on devices that carry it ([coverage](../../../../../docs/coverage.json)).
- E3: 5 unit tests here; not reviewed whether their expected values come from the datasheet or from the model.
- E3 (robustness): `tests/fuzz.rs` sends it any I2C transaction without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 4 entries under [Known discrepancies](#known-discrepancies).

## Datasheets

- [Datasheet rev 7, copy hosted by Espressif](https://dl.espressif.com/dl/schematics/Audio_ES8311.pdf)
- [ES8311.DS.pdf](https://files.waveshare.com/wiki/common/ES8311.DS.pdf) (files.waveshare.com copy, from the research)
- [ES8311.pdf](https://m5stack-doc.oss-cn-shenzhen.aliyuncs.com/1157/ES8311.pdf) (m5stack-doc.oss-cn-shenzhen.aliyuncs.com copy, from the research)
- [ES8311.pdf](https://m5stack.oss-cn-shenzhen.aliyuncs.com/resource/docs/products/atom/Atomic%20Echo%20Base/ES8311.pdf) (m5stack.oss-cn-shenzhen.aliyuncs.com copy, from the research)
- No official datasheet from the maker linked yet (the copies above are mirrors).

## Reference drivers

- [esp_codec_dev es8311.c](https://github.com/espressif/esp-adf/blob/dc76461e6e24b021d3d33f51281ed0b5206f7a9b/components/esp_codec_dev/device/es8311/es8311.c)
- [linux es8311.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/sound/soc/codecs/es8311.c)
- [ESPHome es8311.cpp](https://github.com/esphome/esphome/blob/e7756d910d1228a6e7b5d4227cc49322ab385fee/esphome/components/es8311/es8311.cpp)

## Devices using it (111 families, 122 variants)

[espressif/esp32_korvo](../../../../../devices/espressif/src/esp32_korvo), [espressif/esp32_p4_function_ev_board](../../../../../devices/espressif/src/esp32_p4_function_ev_board), [espressif/esp32_s3_box](../../../../../devices/espressif/src/esp32_s3_box), [espressif/esp32_s3_box_3](../../../../../devices/espressif/src/esp32_s3_box_3), [espressif/esp32_s3_korvo_1](../../../../../devices/espressif/src/esp32_s3_korvo_1), [espressif/esp32_s3_korvo_2](../../../../../devices/espressif/src/esp32_s3_korvo_2), [espressif/esp32_s3_lcd_ev_board](../../../../../devices/espressif/src/esp32_s3_lcd_ev_board), [espressif/esp_vocat](../../../../../devices/espressif/src/esp_vocat), [espressif/sparkbot](../../../../../devices/espressif/src/sparkbot), [m5stack/atom_echos3r](../../../../../devices/m5stack/src/atom_echos3r), [m5stack/atoms3r_cam_m12_echo_base](../../../../../devices/m5stack/src/atoms3r_cam_m12_echo_base), [m5stack/atoms3r_echo_base](../../../../../devices/m5stack/src/atoms3r_echo_base), [m5stack/atoms3r_echo_pyramid](../../../../../devices/m5stack/src/atoms3r_echo_pyramid), [m5stack/chain_captain](../../../../../devices/m5stack/src/chain_captain), [m5stack/corep4x](../../../../../devices/m5stack/src/corep4x), [m5stack/sticks3](../../../../../devices/m5stack/src/sticks3), [m5stack/stopwatch](../../../../../devices/m5stack/src/stopwatch), [espressif/esp32_s31_function_coreboard_1](../../../../../devices/espressif/src/esp32_s31_function_coreboard_1), [espressif/esp_mosaico](../../../../../devices/espressif/src/esp_mosaico), and 92 more: see [the catalog](../../../../../docs/catalog.md).
