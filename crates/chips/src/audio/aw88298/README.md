# AW88298

Awinic amplifier, I2C + I2S, I2C address 0x36.

## For the model

- Smart amplifier: I2S audio in, I2C control (CoreS3). esp_codec_dev checks the ID register 0x00 (0x1852).
- m5emu: not modelled.

## Datasheets

- [AW88298.PDF](https://m5stack.oss-cn-shenzhen.aliyuncs.com/resource/docs/datasheet/core/K128%20CoreS3/AW88298.PDF) (m5stack.oss-cn-shenzhen.aliyuncs.com copy, from the research)
- No official datasheet from the maker linked yet (the copies above are mirrors).

## Reference drivers

- [esp-adf: device/aw88298](https://github.com/espressif/esp-adf/tree/master/components/esp_codec_dev/device/aw88298)
- [M5Unified: utility/Speaker_Class.inl](https://github.com/m5stack/M5Unified/blob/master/src/utility/Speaker_Class.inl)

## Devices using it (2 families, 2 variants)

[m5stack/cores3](../../../../../devices/m5stack/src/cores3), [m5stack/stackchan](../../../../../devices/m5stack/src/stackchan)
