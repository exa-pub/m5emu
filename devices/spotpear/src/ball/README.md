# Spotpear "Ball" (1.28" round, v1/v2/v3)

ESP32-S3 board with a 1.28" 240x240 TFT LCD (GC9A01 / GC9A01A, SPI) display; audio: ES8311 + ES7210 + v3: NS4150B; v1 I2S amp and v2 amp not named; camera: v3 only: GC0308 (0.3 MP SKU) or OV5640 (5 MP SKU).

Research records: `spotpear-ball` (fit good). Emulated as `--device spotpear-ball-v1` ([mod.rs](mod.rs), [device.toml](device.toml)):
the GC9A01 round panel (its glass mirrored in X, as the image draws it), the I2S microphone and
amplifier and BOOT. Proven with Spotpear's v1 image (xiaozhi 1.6.2 on the bread-compact board
code: its Wi-Fi setup screen in Chinese). v2 is Spotpear's ESP32-S3 AI driver board, emulated as
`--device sp-esp32-s3-1.28-box` ([esp32_s3_ai_driver_board](../esp32_s3_ai_driver_board)), where
xiaozhi's `spotpear-sp-esp32-s3-1.28-box` image is proven. v3 is emulated as
`--device spotpear-ball-v3` (OV5640, ES8311 + ES7210) and `spotpear-ball-v3-low` (GC0308, ES8311):
the GC9A01, the codecs and NS4150B, the camera on the codec's I2C bus, the microSD on a one-bit SD
bus; Spotpear's two v3 images are proven (camera, SD card, codecs, Wi-Fi setup screen). Pins from
Spotpear's xiaozhi 2.1.0 source (Google Drive archive linked from the v3 wiki) and the schematic.

Known discrepancies: v1's microphone and amplifier are generic parts; that the 0.3 MP v3 SKU has
no ES7210 is taken from its build (which uses the ES8311 alone) and RealDeco's v3-low YAML; v3's
touch FPC, its MP2636 and the GPIO 3 latch are not modelled.

## Summary

- SoC: ESP32-S3, in v1/v2: N16R8 per Spotpear title; v3: ESP32-S3R8 chip + W25Q256 flash per schematic, 2 cores at 240 MHz; flash size unknown, 8 MB octal PSRAM
- Display: 1.28" 240x240 TFT LCD (GC9A01 / GC9A01A, SPI); touch v2: CST816 (Hynitron) per ESPHome YAML; v3: on the 15-pin touch FPC, IC not named
- Audio: ES8311 + ES7210 + v3: NS4150B; v1 I2S amp and v2 amp not named; mics: ? x v3: 2x AOS3729A-T42; duplex full, echo reference board-loopback (v3: the ES8311 output into the ES7210 MIC3 through R36/R74 on the schematic, wired in the model for `spotpear-ball-v3`; v1 has an I2S microphone and amplifier, no codec)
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

Other parts: WS2812B (RGB LED GPIO48); TF slot (v2/v3; SPI on v3) (storage); XC6206 2.8 V / 1.5 V (v3) (camera rails)

## Links

- product: https://spotpear.cn/shop/ESP32-S3-N16R8-AI-DeepSeek-XiaoZhi-XiaGe-Qwen-DouBao-1.28-inch-LCD.html
- product: https://spotpear.com/index.php/shop/ESP32-S3-1.28-inch-Camera-LCD-Display-Deepseek/ESP32-S3-1.28inch-AI-legs-Bat-5MP-CAM.html
- wiki: https://github.com/RealDeco/xiaozhi-esphome/blob/main/devices/Spotpear%20Balls/README.md
- schematic: https://cdn.static.spotpear.com/uploads/picture/learn/ESP32/ESP32-S3-1.28-CAM/ESP32S3-1.28inch-AI-CAM.pdf
- firmware: [ESPHome YAMLs (RealDeco, Ball v1/v2; v3 under development)](https://github.com/RealDeco/xiaozhi-esphome/blob/main/devices/Spotpear%20Balls)
- firmware: [xiaozhi upstream board spotpear/sp-esp32-s3-1.28-box (v2 hardware)](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/spotpear/sp-esp32-s3-1.28-box)
- firmware: [Spotpear wiki, v1 (no-legs) firmware, menuconfig 'ESP32-S3-1.28-AI'](https://spotpear.cn/wiki/ESP32-S3-N16R8-AI-DeepSeek-XiaoZhi-XiaGe-Qwen-DouBao-1.28-inch-LCD.html)
- firmware: [Spotpear wiki, v3 camera version, menuconfig 'Spotpear ESP32-S3-1.28-CAM' / '-CAM-LOW'](https://spotpear.com/index.php/wiki/ESP32-S3-1.28-inch-Camera-LCD-Display-Deepseek.html); its [xiaozhi 2.1.0 source](https://drive.google.com/file/d/1WIrLLpS7OxHll7KD5v6kePZM50hAtzlf/view) (`main/boards/sp-esp32-s3-1.28-cam{,-low}`)
- sources: [xiaozhi-esphome: HW/ball_v1_hw.yaml](https://github.com/RealDeco/xiaozhi-esphome/blob/main/devices/Under_Development/Modular/HW/ball_v1_hw.yaml), [xiaozhi-esphome: HW/ball_v2_hw.yaml](https://github.com/RealDeco/xiaozhi-esphome/blob/main/devices/Under_Development/Modular/HW/ball_v2_hw.yaml), [xiaozhi-esphome: HW/ball_v3-sendspin_hw.yaml](https://github.com/RealDeco/xiaozhi-esphome/blob/main/devices/Under_Development/Modular/HW/ball_v3-sendspin_hw.yaml), [xiaozhi-esphome: HW/ball_v3-low-sendspin_hw.yaml](https://github.com/RealDeco/xiaozhi-esphome/blob/main/devices/Under_Development/Modular/HW/ball_v3-low-sendspin_hw.yaml), [xiaozhi-esp32: sp-esp32-s3-1.28-box/config.h](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/spotpear/sp-esp32-s3-1.28-box/config.h)
- runnable images: [firmware.toml](firmware.toml)

## Looks

- inputs: BOOT key (GPIO0); power key; optional touch (v2/v3)
- battery: v1: none; v2/v3: optional LiPo (-Bat SKUs)

## Confidence

medium - 'Ball' is RealDeco's name for three Spotpear 1.28-inch round hardware revisions. v1 = Spotpear's original no-legs ESP32-S3-1.28inch-AI (display pins DC10/CS13/SCLK14/MOSI17/RST18/BL3 match Spotpear's wiki); v2 = the 'legs' version, whose pinout matches xiaozhi spotpear/sp-esp32-s3-1.28-box exactly (so the census guess 'same hardware as the 1.28 Box' holds for v2); v3 = ESP32-S3-1.28inch-AI-legs-Bat CAM, read from Spotpear's schematic (ESP32-S3R8, W25Q256 = 32 MB flash, ES8311+ES7210, NS4150B, MP2636). RealDeco 'v3-low' (no ES7210, no camera in YAML) appears to match the 0.3 MP SKU, whose page says 'no voice barge-in': unverified. Flash: v1/v2 16 MB per title, v3 32 MB per schematic, so null at the device level. v1 mic/amp parts unknown.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 3 proofs on 3 of 3 devices ([firmware.toml](firmware.toml)), 3 with console checks, 3 with a golden recorded from the emulator; they reached 8 of 9 modelled parts, not ns4150b ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 2 guesses marked in the code.
