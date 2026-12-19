# Spotpear "Ball" (1.28" round, v1/v2/v3)

ESP32-S3 board with a 1.28" 240x240 round TFT LCD (GC9A01). "Ball" is RealDeco's name for three
Spotpear hardware revisions: v1 is the original ESP32-S3-1.28inch-AI without legs, v2 the "legs"
version (Spotpear's AI driver board, emulated as `--device sp-esp32-s3-1.28-box` in
[esp32_s3_ai_driver_board](../esp32_s3_ai_driver_board)), v3 the ESP32-S3-1.28inch-AI-legs-Bat
with a camera.

Emulated as `--device spotpear-ball-v1` ([mod.rs](mod.rs), [device.toml](device.toml)): the
GC9A01 (its glass mirrored in X, as the image draws it), the I2S microphone and amplifier and
BOOT. v3 is emulated as `--device spotpear-ball-v3` (OV5640, ES8311 + ES7210) and
`spotpear-ball-v3-low` (GC0308, ES8311): the GC9A01, the codecs and NS4150B, the camera on the
codec's I2C bus, the microSD on a one-bit SD bus. Pins from Spotpear's xiaozhi 2.1.0 source and
the schematic. Firmware: [firmware.toml](firmware.toml).

## Summary

- SoC: ESP32-S3, 2 cores at 240 MHz, 8 MB octal PSRAM; v1/v2: N16R8 (16 MB flash) per Spotpear's
  title; v3: ESP32-S3R8 + W25Q256 (32 MB flash) per the schematic
- Display: 1.28" 240x240 TFT LCD (GC9A01 / GC9A01A, SPI); touch v2: CST816 per the ESPHome YAML;
  v3: on the 15-pin touch FPC, IC not named
- Audio: ES8311 + ES7210 + v3: NS4150B; v1 I2S amp and v2 amp not named; mics: ? x v3: 2x
  AOS3729A-T42; duplex full, echo reference board-loopback (v3: the ES8311 output into the
  ES7210 MIC3 through R36/R74 on the schematic, wired in the model for `spotpear-ball-v3`; v1 has an I2S microphone and amplifier, no codec)
- Camera: v3 only: GC0308 (0.3 MP SKU) or OV5640 (5 MP SKU)

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| codec | [ES7210](../../../../crates/chips/src/audio/es7210) | I2C + I2S/TDM |
| amp | [NS4150B](../../../../crates/chips/src/audio/ns4150b) | analog (GPIO enable) |
| mic | [AOS3729A-T42](../../../../crates/chips/src/audio/aos3729a_t42) | analog |
| display | [GC9A01](../../../../crates/chips/src/display/gc9a01) | SPI |
| touch | [CST816](../../../../crates/chips/src/touch/cst816) | I2C |
| camera | [GC0308](../../../../crates/chips/src/camera/gc0308) | DVP |
| camera (alt) | [OV5640](../../../../crates/chips/src/camera/ov5640) | DVP |
| power | [MP2636](../../../../crates/chips/src/power/mp2636) | none |

Other parts: WS2812B (RGB LED, GPIO 48); TF slot (v2/v3; SPI on v3); XC6206 2.8 V / 1.5 V (v3
camera rails)

## Links

- product: https://spotpear.cn/shop/ESP32-S3-N16R8-AI-DeepSeek-XiaoZhi-XiaGe-Qwen-DouBao-1.28-inch-LCD.html
- product: https://spotpear.com/index.php/shop/ESP32-S3-1.28-inch-Camera-LCD-Display-Deepseek/ESP32-S3-1.28inch-AI-legs-Bat-5MP-CAM.html
- schematic (v3): https://cdn.static.spotpear.com/uploads/picture/learn/ESP32/ESP32-S3-1.28-CAM/ESP32S3-1.28inch-AI-CAM.pdf
- [Spotpear wiki, v1](https://spotpear.cn/wiki/ESP32-S3-N16R8-AI-DeepSeek-XiaoZhi-XiaGe-Qwen-DouBao-1.28-inch-LCD.html)
  (menuconfig 'ESP32-S3-1.28-AI'; display pins DC 10, CS 13, SCLK 14, MOSI 17, RST 18, BL 3)
- [Spotpear wiki, v3](https://spotpear.com/index.php/wiki/ESP32-S3-1.28-inch-Camera-LCD-Display-Deepseek.html)
  (menuconfig 'Spotpear ESP32-S3-1.28-CAM' / '-CAM-LOW') and its
  [xiaozhi 2.1.0 source](https://drive.google.com/file/d/1WIrLLpS7OxHll7KD5v6kePZM50hAtzlf/view)
  (`main/boards/sp-esp32-s3-1.28-cam{,-low}`)
- [xiaozhi sp-esp32-s3-1.28-box](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/spotpear/sp-esp32-s3-1.28-box)
  (v2; its [config.h](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/spotpear/sp-esp32-s3-1.28-box/config.h)
  matches v2's pinout)
- RealDeco ESPHome: [Ball README](https://github.com/RealDeco/xiaozhi-esphome/blob/main/devices/Spotpear%20Balls/README.md),
  [YAMLs](https://github.com/RealDeco/xiaozhi-esphome/blob/main/devices/Spotpear%20Balls),
  hardware: [v1](https://github.com/RealDeco/xiaozhi-esphome/blob/main/devices/Under_Development/Modular/HW/ball_v1_hw.yaml), [v2](https://github.com/RealDeco/xiaozhi-esphome/blob/main/devices/Under_Development/Modular/HW/ball_v2_hw.yaml),
  [v3](https://github.com/RealDeco/xiaozhi-esphome/blob/main/devices/Under_Development/Modular/HW/ball_v3-sendspin_hw.yaml), [v3-low](https://github.com/RealDeco/xiaozhi-esphome/blob/main/devices/Under_Development/Modular/HW/ball_v3-low-sendspin_hw.yaml)

## Looks

- inputs: BOOT key (GPIO 0); power key; optional touch (v2/v3)
- battery: v1: none; v2/v3: optional LiPo (-Bat SKUs)

## Known discrepancies

- v1's microphone and amplifier are generic parts (the real ones are not known).
- That the 0.3 MP v3 SKU has no ES7210 is taken from its build (which uses the ES8311 alone) and
  RealDeco's v3-low YAML (no ES7210, no camera); its page says "no voice barge-in". Unverified.
- v3's touch FPC, its MP2636 and the GPIO 3 latch are not modelled.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 3 proofs on 3 of 3 devices ([firmware.toml](firmware.toml)), 3 with console checks, 3 with a golden (recorded here); they reached 8 of 9 modelled parts, not ns4150b ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 2 guesses marked in the code.
