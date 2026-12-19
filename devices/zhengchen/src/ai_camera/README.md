# Zhengchen AI Camera (征辰科技)

ESP32-S3 xiaozhi board with a 320x240 TFT LCD (ST7789, SPI), a camera and two microphones, in a
Wi-Fi and a 4G (ML307) build that share pins. Its pin map (PCA9557 0x19, ES7210 0x82, DVP pins,
LCD on 40/41/39) closely follows the [LCKFB SZPI ESP32-S3](../../../lckfb/src/szpi_esp32_s3).

Emulated as `--device zhengchen-cam` ([mod.rs](mod.rs), [device.toml](device.toml)): the ST7789
behind the PCA9557 (LCD select, amplifier enable, camera power-down), the ES8311 and ES7210, the
camera, the WS2812, BOOT and volume keys. Firmware: [firmware.toml](firmware.toml).

## Summary

- SoC: ESP32-S3 N16R8 (the listing's title), 2 cores at 240 MHz; 16 MB flash, 8 MB octal PSRAM;
  module or bare chip not confirmed
- Audio: ES8311 + ES7210; mics: 2 x analog MEMS; duplex full, echo reference board-loopback
  (unverified: ES7210 MIC3 as xiaozhi's AUDIO_INPUT_REFERENCE and BoxAudioCodec read it, no
  schematic read; wired in the model)
- Camera: yes, sensor unnamed

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| codec | [ES7210](../../../../crates/chips/src/audio/es7210) | I2C + I2S/TDM |
| display | [ST7789](../../../../crates/chips/src/display/st7789) | SPI |
| modem | [ML307](../../../../crates/chips/src/radio/ml307) | UART (AT) |
| ioexp | [PCA9557](../../../../crates/chips/src/io_expander/pca9557) | I2C |

Other parts: WS2812-type LED (status LED on GPIO 48)

## Links

- product: https://e.tb.cn/h.hBc8Gcx9cUluJJO ([item](https://item.taobao.com/item.htm?id=961460244824))
- xiaozhi boards: [cam-ml307](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/zhengchen/cam-ml307), [cam](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/zhengchen/cam); their READMEs say the vendor's
  'modified' (魔改) firmware is maintained separately

## Looks

- inputs: BOOT (GPIO 0); volume+ (GPIO 3); volume- (GPIO 46)
- battery: LiPo; ADC1_CH9 (GPIO 10)

## Known discrepancies

- The camera sensor is not named; it is taken to be the GC0308 of the LCKFB SZPI board whose
  design this one repeats, and the amplifier to be its NS4150B.
- The board is taken to be on USB and charging (GPIO 47 high); the battery ADC and the 4G build's
  ML307 are not modelled.
- The looks are a guess.
- Unverified: the display's size, the mic parts, the battery and the charger.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 1 with a golden (recorded here); they reached 5 of 7 modelled parts, not ml307, ns4150b ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 2 guesses marked in the code.
