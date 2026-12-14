# ES8156

Everest Semiconductor stereo DAC, I2C + I2S. I2C address 0x08 ([ESPHome](https://github.com/esphome/esphome/blob/e7756d910d1228a6e7b5d4227cc49322ab385fee/esphome/components/es8156/audio_dac.py#L23); esp_codec_dev 8-bit 0x10).

## For the model

- Chip ID registers 0xFD/0xFE and version 0xFF ([esp_codec_dev es8156_reg.h](https://github.com/espressif/esp-adf/blob/dc76461e6e24b021d3d33f51281ed0b5206f7a9b/components/esp_codec_dev/device/es8156/es8156_reg.h#L68)); the values are not in the drivers checked (unverified).
- m5emu: not modelled.

## Datasheets

- [Product brief (Everest)](http://www.everest-semi.com/pdf/ES8156%20PB.pdf)

## Reference drivers

- [esp_codec_dev es8156.c](https://github.com/espressif/esp-adf/blob/dc76461e6e24b021d3d33f51281ed0b5206f7a9b/components/esp_codec_dev/device/es8156/es8156.c)
- [ESPHome es8156.cpp](https://github.com/esphome/esphome/blob/e7756d910d1228a6e7b5d4227cc49322ab385fee/esphome/components/es8156/es8156.cpp)

## Devices using it (1 families, 1 variants)

[espressif/esp32_s3_box_lite](../../../../../devices/espressif/src/esp32_s3_box_lite)
