# ES7210

Everest Semiconductor codec / ADC / DAC, I2C + I2S/TDM, I2C address 0x40-0x43 (AD0/AD1).

## For the model

- Four-channel audio ADC with I2S/TDM output. On esp-box style boards MIC1/MIC2 are microphones and MIC3 carries the DAC output as the echo reference.
- m5emu: not modelled.

## Datasheets

- [Product brief (Everest)](http://www.everest-semi.com/pdf/ES7210%20PB.pdf)
- [Datasheet rev 21 (Waveshare copy)](https://files.waveshare.com/wiki/common/ES7210_DS.pdf)
- [ES7210-datasheet.pdf](https://files.waveshare.com/wiki/common/ES7210-datasheet.pdf) (files.waveshare.com copy, from the research)
- [ES7210.PDF](https://m5stack.oss-cn-shenzhen.aliyuncs.com/resource/docs/datasheet/core/K128%20CoreS3/ES7210.PDF) (m5stack.oss-cn-shenzhen.aliyuncs.com copy, from the research)

## Reference drivers

- [esp-adf: device/es7210](https://github.com/espressif/esp-adf/tree/master/components/esp_codec_dev/device/es7210)
- [esp-bsp: components/es7210](https://github.com/espressif/esp-bsp/tree/master/components/es7210)
- [xiaozhi-esp32: codecs/box_audio_codec.cc](https://github.com/78/xiaozhi-esp32/blob/main/main/audio/codecs/box_audio_codec.cc)

## Devices using it (49 families, 53 variants)

[espressif/esp32_korvo](../../../../../devices/espressif/src/esp32_korvo), [espressif/esp32_s3_box](../../../../../devices/espressif/src/esp32_s3_box), [espressif/esp32_s3_box_3](../../../../../devices/espressif/src/esp32_s3_box_3), [espressif/esp32_s3_korvo_1](../../../../../devices/espressif/src/esp32_s3_korvo_1), [espressif/esp32_s3_korvo_2](../../../../../devices/espressif/src/esp32_s3_korvo_2), [espressif/esp32_s3_lcd_ev_board](../../../../../devices/espressif/src/esp32_s3_lcd_ev_board), [espressif/esp_vocat](../../../../../devices/espressif/src/esp_vocat), [m5stack/atoms3r_echo_pyramid](../../../../../devices/m5stack/src/atoms3r_echo_pyramid), [m5stack/corep4x](../../../../../devices/m5stack/src/corep4x), [m5stack/cores3](../../../../../devices/m5stack/src/cores3), [m5stack/stackchan](../../../../../devices/m5stack/src/stackchan), [m5stack/tab5](../../../../../devices/m5stack/src/tab5), [alientek/atk_dnesp32s3_box3](../../../../../devices/alientek/src/atk_dnesp32s3_box3), [assistant_core/box_1_83_2mic](../../../../../devices/assistant_core/src/box_1_83_2mic), [assistant_core/box_2_0_touch](../../../../../devices/assistant_core/src/box_2_0_touch), [chd/esp32_s3_box](../../../../../devices/chd/src/esp32_s3_box), [cyberai/vocat](../../../../../devices/cyberai/src/vocat), [lckfb/szpi_esp32_s3](../../../../../devices/lckfb/src/szpi_esp32_s3), [rymcu/bigsmart](../../../../../devices/rymcu/src/bigsmart), [spotpear/ball](../../../../../devices/spotpear/src/ball), [spotpear/tv](../../../../../devices/spotpear/src/tv), [waveshare/esp32_p4_86_panel](../../../../../devices/waveshare/src/esp32_p4_86_panel), [waveshare/esp32_p4_wifi6_touch_lcd](../../../../../devices/waveshare/src/esp32_p4_wifi6_touch_lcd), [waveshare/esp32_s3_audio_board](../../../../../devices/waveshare/src/esp32_s3_audio_board), [waveshare/esp32_s3_cam](../../../../../devices/waveshare/src/esp32_s3_cam), [waveshare/esp32_s3_lcd_0_85](../../../../../devices/waveshare/src/esp32_s3_lcd_0_85), and 23 more: see [docs/devices.md](../../../../../docs/devices.md).
