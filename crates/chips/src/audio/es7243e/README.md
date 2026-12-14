# ES7243E

Everest Semiconductor stereo audio ADC, I2C + I2S. I2C address 0x10 by default ([ESPHome](https://github.com/esphome/esphome/blob/e7756d910d1228a6e7b5d4227cc49322ab385fee/esphome/components/es7243e/audio_adc.py#L26); esp_codec_dev 8-bit 0x20); SenseCAP Watcher wires it at 0x14 ([xiaozhi config.h](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/boards/sensecap-watcher/config.h#L48)).

## For the model

- Chip ID: 0xFD reads 0x7A, 0xFE reads 0x43 ([ESPHome es7243e_const.h](https://github.com/esphome/esphome/blob/e7756d910d1228a6e7b5d4227cc49322ab385fee/esphome/components/es7243e/es7243e_const.h#L48)).
- m5emu: not modelled.

## Datasheets

- No official datasheet from the maker linked yet.

## Reference drivers

- [esp_codec_dev es7243e.c](https://github.com/espressif/esp-adf/blob/dc76461e6e24b021d3d33f51281ed0b5206f7a9b/components/esp_codec_dev/device/es7243e/es7243e.c)
- [ESPHome es7243e.cpp](https://github.com/esphome/esphome/blob/e7756d910d1228a6e7b5d4227cc49322ab385fee/esphome/components/es7243e/es7243e.cpp)

## Devices using it (3 families, 3 variants)

[espressif/esp32_s3_box_lite](../../../../../devices/espressif/src/esp32_s3_box_lite), [dfrobot/unihiker_k10](../../../../../devices/dfrobot/src/unihiker_k10), [seeed/sensecap_watcher](../../../../../devices/seeed/src/sensecap_watcher)
