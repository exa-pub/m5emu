# ES8311

Everest Semiconductor codec / ADC / DAC, I2C + I2S, I2C address 0x18 (0x19 with CE high).

## For the model

- Mono codec, ADC + DAC. Chip ID registers 0xFD/0xFE read 0x83/0x11. The register map is in the separate ES8311 user guide. Can take its clock from SCLK when there is no MCLK. On many boards its DAC output is also the AEC reference (internal or wired into an ES7210 input).
- m5emu: not modelled.

## Datasheets

- [Datasheet rev 7, copy hosted by Espressif](https://dl.espressif.com/dl/schematics/Audio_ES8311.pdf)
- [ES8311.DS.pdf](https://files.waveshare.com/wiki/common/ES8311.DS.pdf) (files.waveshare.com copy, from the research)
- [ES8311.pdf](https://m5stack-doc.oss-cn-shenzhen.aliyuncs.com/1157/ES8311.pdf) (m5stack-doc.oss-cn-shenzhen.aliyuncs.com copy, from the research)
- [ES8311.pdf](https://m5stack.oss-cn-shenzhen.aliyuncs.com/resource/docs/products/atom/Atomic%20Echo%20Base/ES8311.pdf) (m5stack.oss-cn-shenzhen.aliyuncs.com copy, from the research)
- No official datasheet from the maker linked yet (the copies above are mirrors).

## Reference drivers

- [esp-adf: device/es8311](https://github.com/espressif/esp-adf/tree/master/components/esp_codec_dev/device/es8311)
- [esp-bsp: components/es8311](https://github.com/espressif/esp-bsp/tree/master/components/es8311)
- [xiaozhi-esp32: codecs/es8311_audio_codec.cc](https://github.com/78/xiaozhi-esp32/blob/main/main/audio/codecs/es8311_audio_codec.cc)
- [linux: codecs/es8311.c](https://github.com/torvalds/linux/blob/master/sound/soc/codecs/es8311.c)

## Devices using it (111 families, 122 variants)

[espressif/esp32_korvo](../../../../../devices/espressif/src/esp32_korvo), [espressif/esp32_p4_function_ev_board](../../../../../devices/espressif/src/esp32_p4_function_ev_board), [espressif/esp32_s3_box](../../../../../devices/espressif/src/esp32_s3_box), [espressif/esp32_s3_box_3](../../../../../devices/espressif/src/esp32_s3_box_3), [espressif/esp32_s3_korvo_1](../../../../../devices/espressif/src/esp32_s3_korvo_1), [espressif/esp32_s3_korvo_2](../../../../../devices/espressif/src/esp32_s3_korvo_2), [espressif/esp32_s3_lcd_ev_board](../../../../../devices/espressif/src/esp32_s3_lcd_ev_board), [espressif/esp_vocat](../../../../../devices/espressif/src/esp_vocat), [espressif/sparkbot](../../../../../devices/espressif/src/sparkbot), [m5stack/atom_echos3r](../../../../../devices/m5stack/src/atom_echos3r), [m5stack/atoms3r_cam_m12_echo_base](../../../../../devices/m5stack/src/atoms3r_cam_m12_echo_base), [m5stack/atoms3r_echo_base](../../../../../devices/m5stack/src/atoms3r_echo_base), [m5stack/atoms3r_echo_pyramid](../../../../../devices/m5stack/src/atoms3r_echo_pyramid), [m5stack/chain_captain](../../../../../devices/m5stack/src/chain_captain), [m5stack/corep4x](../../../../../devices/m5stack/src/corep4x), [m5stack/sticks3](../../../../../devices/m5stack/src/sticks3), [m5stack/stopwatch](../../../../../devices/m5stack/src/stopwatch), [espressif/esp32_s31_function_coreboard_1](../../../../../devices/espressif/src/esp32_s31_function_coreboard_1), [espressif/esp_mosaico](../../../../../devices/espressif/src/esp_mosaico), and 92 more: see [docs/devices.md](../../../../../docs/devices.md).
