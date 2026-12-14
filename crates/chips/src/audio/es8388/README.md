# ES8388

Everest Semiconductor codec / ADC / DAC, I2C + I2S, I2C address 0x10 (0x11 with CE high).

## For the model

- Stereo codec; register-compatible with the ES8328 (Linux es8328 driver).
- m5emu: not modelled.

## Datasheets

- [ES8388.pdf](https://m5stack-doc.oss-cn-shenzhen.aliyuncs.com/1141/ES8388.pdf) (m5stack-doc.oss-cn-shenzhen.aliyuncs.com copy, from the research)
- No official datasheet from the maker linked yet (the copies above are mirrors).

## Reference drivers

- [esp-adf: device/es8388](https://github.com/espressif/esp-adf/tree/master/components/esp_codec_dev/device/es8388)
- [xiaozhi-esp32: codecs/es8388_audio_codec.cc](https://github.com/78/xiaozhi-esp32/blob/main/main/audio/codecs/es8388_audio_codec.cc)
- [linux: codecs/es8328.c](https://github.com/torvalds/linux/blob/master/sound/soc/codecs/es8328.c)

## Devices using it (8 families, 8 variants)

[m5stack/tab5](../../../../../devices/m5stack/src/tab5), [alientek/atk_dnesp32s3](../../../../../devices/alientek/src/atk_dnesp32s3), [alientek/atk_dnesp32s3m](../../../../../devices/alientek/src/atk_dnesp32s3m), [labplus/ledong_v2](../../../../../devices/labplus/src/ledong_v2), [labplus/mpython_v3](../../../../../devices/labplus/src/mpython_v3), [raspiaudio/muse_radio](../../../../../devices/raspiaudio/src/muse_radio), [yunliao/yunliao_s3](../../../../../devices/yunliao/src/yunliao_s3), [raspiaudio/muse_luxe](../../../../../devices/raspiaudio/src/muse_luxe)
