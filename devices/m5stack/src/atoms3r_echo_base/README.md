# M5Stack AtomS3R + Echo Base

`atoms3r-echo-base`, an ESP32-S3 device with a 0.85" 128x128 IPS LCD (ST7735S on the current V1B,
GC9107 on earlier units: `--lcd GC9107-128x128`); audio: ES8311 + NS4150B on the Atomic Echo Base.

- Product pages: <https://docs.m5stack.com/en/core/AtomS3R>, <https://docs.m5stack.com/en/atom/Atomic%20Echo%20Base>
- Description and looks: [device.toml](device.toml); official firmware: [firmware.toml](firmware.toml)
- Parts on pins and wiring: [mod.rs](mod.rs) (from xiaozhi's board and M5GFX's AtomS3R data)

Emulated: the AtomS3R User Demo v0.3 boots and pages on the screen key; xiaozhi v2.6.0 reads the
panel's ID, takes it for the ST7735S, boots to WiFi configuration and plays its prompt; the
backlight is the LP5562's W channel. The looks are approximate.

## Summary

- SoC: ESP32-S3, in ESP32-S3-PICO-1-N8R8, 2 cores at 240 MHz; 8 MB flash, 8 MB octal PSRAM
- Display: 0.85" 128x128 IPS LCD (ST7735S (current V1B) or GC9107 (earlier units), SPI)
- Audio: ES8311 + NS4150B; mics: 1 x MSM381A3729H9BPC; duplex full, echo reference codec-internal

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| amp | [NS4150B](../../../../crates/chips/src/audio/ns4150b) | analog (GPIO enable) |
| mic | [MSM381A3729H9BPC](../../../../crates/chips/src/audio/msm381a3729h9bpc) | analog |
| display | [ST7735](../../../../crates/chips/src/display/st7735s) | SPI |
| display (alt) | [GC9107](../../../../crates/chips/src/display/gc9107) | SPI |
| ioexp | [PI4IOE5V6408](../../../../crates/chips/src/io_expander/pi4ioe5v6408) | I2C |
| imu | [BMI270](../../../../crates/chips/src/motion/bmi270) | I2C |

Other parts: LP5562 (4-channel LED driver: RGB LED + LCD backlight (W)); NH-B2020RGBA-HF (RGB LED); PMS150G-U6 (small helper MCU (U7))

## Links

- product: https://docs.m5stack.com/en/core/AtomS3R
- product: https://docs.m5stack.com/en/atom/Atomic%20Echo%20Base
- schematic: https://m5stack-doc.oss-cn-shenzhen.aliyuncs.com/680/Sch_M5_AtomS3R_V1B_v0.4.1.pdf
- schematic: https://m5stack-doc.oss-cn-shenzhen.aliyuncs.com/903/Sch_ECHO_Base_v1.0.pdf
- datasheet: https://m5stack.oss-cn-shenzhen.aliyuncs.com/resource/docs/products/core/AtomS3R/esp32-s3-pico-1_datasheet_en.pdf
- datasheet: https://m5stack.oss-cn-shenzhen.aliyuncs.com/resource/docs/products/atom/Atomic%20Echo%20Base/ES8311.pdf
- datasheet: https://m5stack.oss-cn-shenzhen.aliyuncs.com/resource/docs/products/atom/Atomic%20Echo%20Base/MEMS.pdf
- datasheet: https://m5stack.oss-cn-shenzhen.aliyuncs.com/resource/docs/products/atom/Atomic%20Echo%20Base/NS4150B.pdf
- firmware: [xiaozhi m5stack/atoms3r-echo-base](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/m5stack/atoms3r-echo-base)
- firmware: [M5Stack ESPHome voice satellite (official)](https://github.com/m5stack/esphome-yaml/blob/main/examples/voice-assistant/atoms3r-voice-base-satellite.factory.yaml)
- firmware: [M5Stack ESPHome base package](https://github.com/m5stack/esphome-yaml/blob/main/common/atoms3r-voice-base-satellite.yaml)
- firmware: [M5Stack HA tutorial](https://docs.m5stack.com/en/homeassistant/applications/voice_assistant/atoms3r_atomic_voice_base)
- sources: [M5GFX: boards/m5atoms3r.json](https://github.com/m5stack/M5GFX/tree/master/extras/board_spec/boards/m5atoms3r.json), [esp-adf: include/es8311_codec.h](https://github.com/espressif/esp-adf/blob/master/components/esp_codec_dev/device/include/es8311_codec.h), [xiaozhi-esp32: codecs/es8311_audio_codec.cc](https://github.com/78/xiaozhi-esp32/blob/main/main/audio/codecs/es8311_audio_codec.cc), [shop.m5stack.com](https://shop.m5stack.com/products/atoms3r-ai-chatbot-kit-8mb-psram-v1b)
- runnable images: [firmware.toml](firmware.toml)

## Looks

- AtomS3R 24.0 x 24.0 x 12.9 mm, 6.6 g, 128x128 screen on top that is also the button ([docs](https://docs.m5stack.com/en/core/AtomS3R)); Atomic Echo Base 24.0 x 24.0 x 14.1 mm, 6.5 g
- 3D models: [AtomS3R STL](https://github.com/m5stack/M5_Hardware/tree/master/Products/C126_AtomS3R/Structures), [Echo Base STL](https://github.com/m5stack/M5_Hardware/tree/master/Products/A149_Atomic_Voice_Base/Structures)
- inputs: button: screen-press user button (G41) + reset; imu: BMI270 (Bosch Sensortec) - 0x68 on SYS I2C (G45/G0); ir: MHS153IRCT (MEIHUA) - IR transmitter (G47)

## Confidence

high - All key parts on official schematics. Display controller varies by revision: docs/kit spec say ST7735 (V1B), M5GFX and xiaozhi auto-detect ST7735S vs GC9107. BMM150 not listed for the display AtomS3R V1B (only on CAM/M12). Panel maker and amp wattage unknown.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 3 proofs on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 3 with a golden recorded from the emulator; they reached 5 of 7 modelled parts, not gc9107, ns4150b ([coverage](../../../../docs/coverage.json)).
- E3: 2 unit tests.
