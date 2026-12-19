# M5Stack Atom EchoS3R / Atom VoiceS3R

Emulated as `atom-echos3r`. The Atom EchoS3R and the Atom VoiceS3R are one product (SKU
C126-ECHO), renamed by M5Stack; the shop and the docs' tutorials still say EchoS3R. Parts on pins
and wiring: [mod.rs](mod.rs) (from the schematics and xiaozhi's board); description and looks:
[device.toml](device.toml); official firmware: [firmware.toml](firmware.toml).

## Summary

- SoC: ESP32-S3, in ESP32-S3-PICO-1-N8R8, 2 cores at 240 MHz; 8 MB flash, 8 MB octal PSRAM
- Display: none
- Audio: ES8311 + NS4150B (wattage unknown); mics: 1 x MSM381A3729H9BPC; duplex full, echo
  reference codec-internal

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| amp | [NS4150B](../../../../crates/chips/src/audio/ns4150b) | analog (GPIO enable) |
| mic | [MSM381A3729H9BPC](../../../../crates/chips/src/audio/msm381a3729h9bpc) | analog |

Other parts: PMS150G-U6 (small MCU on the shared AtomS3R mainboard design (LED/backlight helper))

## Links

- product: https://docs.m5stack.com/en/core/Atom_VoiceS3R
- schematic: https://m5stack-doc.oss-cn-shenzhen.aliyuncs.com/1182/Sch_M5_AtomS3R_v0.4.1.pdf
- schematic: https://m5stack-doc.oss-cn-shenzhen.aliyuncs.com/1182/Sch_M5_AtomEchoS3R_Audio_v1.0_20250716.pdf
- datasheet: https://m5stack.oss-cn-shenzhen.aliyuncs.com/resource/docs/products/atom/Atomic%20Echo%20Base/ES8311.pdf
- datasheet: https://m5stack.oss-cn-shenzhen.aliyuncs.com/resource/docs/products/atom/Atomic%20Echo%20Base/NS4150B.pdf
- firmware: [xiaozhi m5stack/atom-echos3r](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/m5stack/atom-echos3r)
- firmware: [M5Stack ESPHome voice satellite (official)](https://github.com/m5stack/esphome-yaml/blob/main/examples/voice-assistant/atom-voices3r-satellite.factory.yaml)
- firmware: [M5Stack ESPHome base package](https://github.com/m5stack/esphome-yaml/blob/main/common/atom-voices3r-satellite-base.yaml)
- firmware: [M5Stack docs: XiaoZhi via M5Burner](https://docs.m5stack.com/en/guide/atomic_voice_base/xiaozhi_voice_assistant)
- firmware: [M5Unified (board_M5AtomVoiceS3R)](https://github.com/m5stack/M5Unified)
- sources: [xiaozhi-esp32: codecs/es8311_audio_codec.cc](https://github.com/78/xiaozhi-esp32/blob/main/main/audio/codecs/es8311_audio_codec.cc),
  [esp-adf: include/es8311_codec.h](https://github.com/espressif/esp-adf/blob/master/components/esp_codec_dev/device/include/es8311_codec.h),
  [shop.m5stack.com](https://shop.m5stack.com/products/atom-echos3r-smart-speaker-dev-kit)

## Looks

- size 24.0 x 24.0 x 16.8 mm, 9.3 g ([docs](https://docs.m5stack.com/en/core/Atom_VoiceS3R)); 3D
  model: [Atom EchoS3R STL](https://github.com/m5stack/M5_Hardware/tree/master/Products/C126-ECHO_Atom_VoiceS3R/Structures)
- inputs: 1 user button (G41) and reset; MHS153IRCT IR LED transmitter (G47); no IMU (footprint U4
  is marked DNP on the schematic)

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 4 proofs on 1 of 1 device ([firmware.toml](firmware.toml)), 4 with console checks, 0 with a golden (recorded here); they reached 1 of 2 modelled parts, not ns4150b ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
