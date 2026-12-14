# ES8374

Everest Semiconductor codec, I2C + I2S. I2C address 0x10 ([esp_codec_dev es8374_codec.h](https://github.com/espressif/esp-adf/blob/dc76461e6e24b021d3d33f51281ed0b5206f7a9b/components/esp_codec_dev/device/include/es8374_codec.h#L17), 8-bit 0x20; its alternative 0x21 is odd in 8-bit form, likely a typo).

## For the model

- Has an on-chip class-D speaker driver: the driver sets its divider in reg 0x08 ([esp_codec_dev es8374.c](https://github.com/espressif/esp-adf/blob/dc76461e6e24b021d3d33f51281ed0b5206f7a9b/components/esp_codec_dev/device/es8374/es8374.c#L444)). Mono or stereo: unverified.
- m5emu: not modelled.

## Datasheets

- No official datasheet from the maker linked yet.

## Reference drivers

- [esp_codec_dev es8374.c](https://github.com/espressif/esp-adf/blob/dc76461e6e24b021d3d33f51281ed0b5206f7a9b/components/esp_codec_dev/device/es8374/es8374.c)

## Devices using it (1 families, 1 variants)

[mixgo/nova](../../../../../devices/mixgo/src/nova)
