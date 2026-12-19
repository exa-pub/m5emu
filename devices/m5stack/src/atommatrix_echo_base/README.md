# M5Stack AtomMatrix + Echo Base

ESP32 board without a display; audio: ES8311 + NS4150B.

Research records: `m5stack-atommatrix-echo-base` (fit poor). Emulated as `--device atommatrix-echo-base` ([mod.rs](mod.rs), [device.toml](device.toml)):
the 25 WS2812C, the face key, the MPU6886, the Echo Base's ES8311, NS4150B and PI4IOE5V6408.
Proven with xiaozhi v2.6.0 (it boots to Wi-Fi setup and the face key starts its audio test)
and with the ATOM Matrix factory test (it starts and scans for Wi-Fi).

Known discrepancies: the MPU6886 (BMI270 on later ATOM Matrix units) shares the Echo Base's
I2C lines (GPIO 25/21), as M5Stack's pin table says; the LED pitch and port places are
estimates.

## Summary

- SoC: ESP32, in ESP32-PICO-D4, 2 cores at 240 MHz; 4 MB flash, no PSRAM
- Display: none
- Audio: ES8311 + NS4150B; mics: 1 x MSM381A3729H9BPC; duplex full, echo reference codec-internal

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32](../../../../crates/soc/esp32) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| amp | [NS4150B](../../../../crates/chips/src/audio/ns4150b) | analog (GPIO enable) |
| mic | [MSM381A3729H9BPC](../../../../crates/chips/src/audio/msm381a3729h9bpc) | analog |
| ioexp | [PI4IOE5V6408](../../../../crates/chips/src/io_expander/pi4ioe5v6408) | I2C |
| imu | [MPU6886](../../../../crates/chips/src/motion/mpu6886) | I2C |
| imu (alt) | [BMI270](../../../../crates/chips/src/motion/bmi270) | I2C |

Other parts: WS2812C-2020 (5x5 RGB LED matrix (25 LEDs, G27); not a display)

## Links

- product: https://docs.m5stack.com/en/core/ATOM%20Matrix
- product: https://docs.m5stack.com/en/atom/Atomic%20Echo%20Base
- schematic: https://m5stack-doc.oss-cn-shenzhen.aliyuncs.com/903/Sch_ECHO_Base_v1.0.pdf
- datasheet: https://m5stack-doc.oss-cn-shenzhen.aliyuncs.com/669/esp32-pico_series_datasheet_en.pdf
- datasheet: https://m5stack.oss-cn-shenzhen.aliyuncs.com/resource/docs/products/atom/Atomic%20Echo%20Base/ES8311.pdf
- datasheet: https://m5stack.oss-cn-shenzhen.aliyuncs.com/resource/docs/products/atom/Atomic%20Echo%20Base/MEMS.pdf
- datasheet: https://m5stack.oss-cn-shenzhen.aliyuncs.com/resource/docs/products/atom/Atomic%20Echo%20Base/NS4150B.pdf
- firmware: [xiaozhi m5stack/atommatrix-echo-base](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/m5stack/atommatrix-echo-base)
- firmware: [M5Unified (Atomic Echo Base speaker support)](https://github.com/m5stack/M5Unified)
- sources: [shop.m5stack.com](https://shop.m5stack.com/products/atom-matrix-esp32-dev-kit-v1-1), [esphome-yaml: common/atoms3r-voice-base-satellite.yaml](https://github.com/m5stack/esphome-yaml/blob/main/common/atoms3r-voice-base-satellite.yaml), [esp-adf: include/es8311_codec.h](https://github.com/espressif/esp-adf/blob/master/components/esp_codec_dev/device/include/es8311_codec.h), [xiaozhi-esp32: codecs/es8311_audio_codec.cc](https://github.com/78/xiaozhi-esp32/blob/main/main/audio/codecs/es8311_audio_codec.cc)
- runnable images: [firmware.toml](firmware.toml)

## Looks

- Atom Matrix 24.0 x 24.0 x 13.8 mm, 7.3 g, 5x5 RGB LED matrix on top; Atomic Echo Base 24.0 x 24.0 x 14.1 mm, 6.5 g ([docs](https://docs.m5stack.com/en/atom/Atomic%20Echo%20Base))
- 3D models: [Atom Matrix STL](https://github.com/m5stack/M5_Hardware/tree/master/Products/C008-B_Atom-Matrix/Structures), [Echo Base STL](https://github.com/m5stack/M5_Hardware/tree/master/Products/A149_Atomic_Voice_Base/Structures)
- inputs: button: 1 programmable button under the LED matrix (G39); imu: MPU6886 (v1.0) / BMI270 (v1.1) (TDK InvenSense / Bosch Sensortec) - 0x68 on G25/G21, the same I2C bus the Echo Base codec uses; ir: IR transmitter (G12)

## Confidence

high - Controller parts from the official page (no Atom Matrix schematic published); Echo Base parts from its schematic and spec. v1.1 swaps MPU6886 for BMI270. USB-UART bridge part unknown. Amp wattage unknown.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 2 proofs on 1 of 1 device ([firmware.toml](firmware.toml)), 2 with console checks, 0 with a golden recorded from the emulator; they reached 3 of 4 modelled parts, not ns4150b ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
