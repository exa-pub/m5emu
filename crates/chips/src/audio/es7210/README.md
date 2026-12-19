# ES7210

Everest Semiconductor four-channel audio ADC, I2C + I2S/TDM. I2C address 0x40-0x43 from AD0/AD1 ([esp-bsp es7210.h](https://github.com/espressif/esp-bsp/blob/850ee485e9b03c32bc2a2bbc433dbfe98c132a6d/components/es7210/include/es7210.h#L35); esp_codec_dev uses the 8-bit form 0x80).

## For the model

- With three or more mics enabled the driver switches the output to TDM (reg 0x12 = 0x02), otherwise I2S (0x00) ([esp_codec_dev es7210.c](https://github.com/espressif/esp-adf/blob/dc76461e6e24b021d3d33f51281ed0b5206f7a9b/components/esp_codec_dev/device/es7210/es7210.c#L230)).
- TDM slot order is MIC1, MIC3, MIC2, MIC4, unlike the gain masks which use MIC numbers ([xiaozhi box_audio_codec.cc](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/audio/codecs/box_audio_codec.cc#L214)).
- On esp-box style boards one input carries the codec output as the echo reference; which one (MIC3?) is unverified.
- Chip-ID registers: none of the drivers checked reads one (unverified).
- m5emu: modelled in [mod.rs](mod.rs); what it does and what is a guess is at its top.

## Known discrepancies

- On the CoreS3 the microphones come through the chip at the gain firmware programs, taken to be
  unchanged at 30 dB (the level the reference driver sets). The reset values are guesses.

## Correctness

[Evidence](../../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (other bullets are kept):

- E4: 140 proofs reached it (96 with console checks, 132 with a golden picture) on 74 devices, of 169 on devices that carry it ([coverage](../../../../../docs/coverage.json)).
- E3: 4 unit tests here; not reviewed whether their expected values come from the datasheet or from the model.
- E3 (robustness): `tests/fuzz.rs` sends it any I2C transaction without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 1 entry under [Known discrepancies](#known-discrepancies).

## Datasheets

- [Product brief (Everest)](http://www.everest-semi.com/pdf/ES7210%20PB.pdf)
- [Datasheet rev 21 (Waveshare copy)](https://files.waveshare.com/wiki/common/ES7210_DS.pdf)
- [ES7210-datasheet.pdf](https://files.waveshare.com/wiki/common/ES7210-datasheet.pdf) (files.waveshare.com copy, from the research)
- [ES7210.PDF](https://m5stack.oss-cn-shenzhen.aliyuncs.com/resource/docs/datasheet/core/K128%20CoreS3/ES7210.PDF) (m5stack.oss-cn-shenzhen.aliyuncs.com copy, from the research)

## Reference drivers

- [esp_codec_dev es7210.c](https://github.com/espressif/esp-adf/blob/dc76461e6e24b021d3d33f51281ed0b5206f7a9b/components/esp_codec_dev/device/es7210/es7210.c)
- [esp-bsp es7210.c](https://github.com/espressif/esp-bsp/blob/850ee485e9b03c32bc2a2bbc433dbfe98c132a6d/components/es7210/es7210.c)
- [ESPHome es7210.cpp](https://github.com/esphome/esphome/blob/e7756d910d1228a6e7b5d4227cc49322ab385fee/esphome/components/es7210/es7210.cpp)

## Devices using it (49 families, 53 variants)

[espressif/esp32_korvo](../../../../../devices/espressif/src/esp32_korvo), [espressif/esp32_s3_box](../../../../../devices/espressif/src/esp32_s3_box), [espressif/esp32_s3_box_3](../../../../../devices/espressif/src/esp32_s3_box_3), [espressif/esp32_s3_korvo_1](../../../../../devices/espressif/src/esp32_s3_korvo_1), [espressif/esp32_s3_korvo_2](../../../../../devices/espressif/src/esp32_s3_korvo_2), [espressif/esp32_s3_lcd_ev_board](../../../../../devices/espressif/src/esp32_s3_lcd_ev_board), [espressif/esp_vocat](../../../../../devices/espressif/src/esp_vocat), [m5stack/atoms3r_echo_pyramid](../../../../../devices/m5stack/src/atoms3r_echo_pyramid), [m5stack/corep4x](../../../../../devices/m5stack/src/corep4x), [m5stack/cores3](../../../../../devices/m5stack/src/cores3), [m5stack/stackchan](../../../../../devices/m5stack/src/stackchan), [m5stack/tab5](../../../../../devices/m5stack/src/tab5), [alientek/atk_dnesp32s3_box3](../../../../../devices/alientek/src/atk_dnesp32s3_box3), [assistant_core/box_1_83_2mic](../../../../../devices/assistant_core/src/box_1_83_2mic), [assistant_core/box_2_0_touch](../../../../../devices/assistant_core/src/box_2_0_touch), [chd/esp32_s3_box](../../../../../devices/chd/src/esp32_s3_box), [cyberai/vocat](../../../../../devices/cyberai/src/vocat), [lckfb/szpi_esp32_s3](../../../../../devices/lckfb/src/szpi_esp32_s3), [rymcu/bigsmart](../../../../../devices/rymcu/src/bigsmart), [spotpear/ball](../../../../../devices/spotpear/src/ball), [spotpear/tv](../../../../../devices/spotpear/src/tv), [waveshare/esp32_p4_86_panel](../../../../../devices/waveshare/src/esp32_p4_86_panel), [waveshare/esp32_p4_wifi6_touch_lcd](../../../../../devices/waveshare/src/esp32_p4_wifi6_touch_lcd), [waveshare/esp32_s3_audio_board](../../../../../devices/waveshare/src/esp32_s3_audio_board), [waveshare/esp32_s3_cam](../../../../../devices/waveshare/src/esp32_s3_cam), [waveshare/esp32_s3_lcd_0_85](../../../../../devices/waveshare/src/esp32_s3_lcd_0_85), and 23 more: see [the catalog](../../../../../docs/catalog.md).
