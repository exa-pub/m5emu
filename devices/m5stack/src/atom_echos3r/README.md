# M5Stack Atom EchoS3R / Atom VoiceS3R

`atom-echos3r`, an ESP32-S3 device without a display; audio: ES8311 + NS4150B.

- Product page: <https://docs.m5stack.com/en/core/Atom_VoiceS3R>
- Description and looks: [device.toml](device.toml); official firmware: [firmware.toml](firmware.toml)
- Parts on pins and wiring: [mod.rs](mod.rs) (from the schematics and xiaozhi's board)

Emulated: xiaozhi v2.6.0 boots to WiFi configuration, plays its prompts through the ES8311 and
NS4150B and takes the key (it moves on to its audio test).

## Summary

- SoC: ESP32-S3, in ESP32-S3-PICO-1-N8R8, 2 cores at 240 MHz; 8 MB flash, 8 MB octal PSRAM
- Display: none
- Audio: ES8311 + NS4150B; mics: 1 x MSM381A3729H9BPC; duplex full, echo reference codec-internal
- Note: One product (SKU C126), renamed by M5Stack (group 1).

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
- sources: [xiaozhi-esp32: codecs/es8311_audio_codec.cc](https://github.com/78/xiaozhi-esp32/blob/main/main/audio/codecs/es8311_audio_codec.cc), [esp-adf: include/es8311_codec.h](https://github.com/espressif/esp-adf/blob/master/components/esp_codec_dev/device/include/es8311_codec.h), [M5_Hardware: Products/C126-ECHO_Atom_VoiceS3R](https://github.com/m5stack/M5_Hardware/tree/master/Products/C126-ECHO_Atom_VoiceS3R), [shop.m5stack.com](https://shop.m5stack.com/products/atom-echos3r-smart-speaker-dev-kit)
- runnable images: [firmware.toml](firmware.toml)

## Looks

- size 24.0 x 24.0 x 16.8 mm, 9.3 g ([docs](https://docs.m5stack.com/en/core/Atom_VoiceS3R)); 3D model: [Atom EchoS3R STL](https://github.com/m5stack/M5_Hardware/tree/master/Products/C126-ECHO_Atom_VoiceS3R/Structures)
- inputs: button: 1 user button (G41) + reset button; ir: MHS153IRCT (MEIHUA) - IR LED transmitter (G47); imu: IMU footprint U4 marked DNP on the VoiceS3R mainboard schematic: no IMU fitted

## Confidence

high - All key parts confirmed on the two official schematics (ESP32-S3-PICO-1-N8R8, ES8311, MSM381A3729H9BPC, NS4150B). Atom EchoS3R and Atom VoiceS3R are the same product (SKU C126-ECHO, renamed; shop handle and docs tutorials still say echos3r; xiaozhi pins equal the docs pin map: I2C 45/0, MCLK 11, BCLK 17, WS 3, DIN 4, DOUT 48, PA 18). Amp wattage unknown. Duplicate of m5stack-atom-voices3r.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 4 proofs on 1 of 1 device ([firmware.toml](firmware.toml)), 4 with console checks, 0 with a golden recorded from the emulator; they reached 1 of 2 modelled parts, not ns4150b ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
