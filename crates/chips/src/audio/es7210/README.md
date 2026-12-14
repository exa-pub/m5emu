# ES7210

Everest Semiconductor ES7210, four-channel audio ADC for microphone arrays (I2C, I2S/TDM out).

- Register map and driver: esp_codec_dev in esp-adf at commit `dc76461e`,
  [es7210_reg.h](https://github.com/espressif/esp-adf/blob/dc76461e6e24b021d3d33f51281ed0b5206f7a9b/components/esp_codec_dev/device/es7210/es7210_reg.h),
  [es7210.c](https://github.com/espressif/esp-adf/blob/dc76461e6e24b021d3d33f51281ed0b5206f7a9b/components/esp_codec_dev/device/es7210/es7210.c)
  (start and stop sequences, gain table, mute, TDM select).
- The CoreS3's start sequence: M5Unified at commit `fb20bf98`,
  [`_microphone_enabled_cb_cores3`](https://github.com/m5stack/M5Unified/blob/fb20bf98cf73416bf15e004cd4b2237972900f7d/src/M5Unified.inl#L1024).
- Model: [mod.rs](mod.rs) — what it does and what is a guess is at its top.
