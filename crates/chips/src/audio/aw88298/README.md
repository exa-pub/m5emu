# AW88298

Awinic AW88298, mono digital-input (I2S) smart class-D speaker amplifier (I2C, 16-bit registers).

- Register map and driver: esp_codec_dev in esp-adf at commit `dc76461e`,
  [aw88298_reg.h](https://github.com/espressif/esp-adf/blob/dc76461e6e24b021d3d33f51281ed0b5206f7a9b/components/esp_codec_dev/device/aw88298/aw88298_reg.h)
  (chip ID 0x1852),
  [aw88298.c](https://github.com/espressif/esp-adf/blob/dc76461e6e24b021d3d33f51281ed0b5206f7a9b/components/esp_codec_dev/device/aw88298/aw88298.c)
  (reset, enable, mute, volume 0x00 = 0 dB to 0xC0 = -96 dB).
- The CoreS3's sequence: M5Unified at commit `fb20bf98`,
  [`_speaker_enabled_cb_cores3`](https://github.com/m5stack/M5Unified/blob/fb20bf98cf73416bf15e004cd4b2237972900f7d/src/M5Unified.inl#L631).
- Model: [mod.rs](mod.rs) — what it does and what is a guess is at its top.
