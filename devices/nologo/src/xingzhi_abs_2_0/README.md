# Nologo Xingzhi ABS 2.0 (无名科技星智)

ESP32-S3 AI box in an ABS case with a 1.54" 240x240 TFT LCD (ST7789, SPI), an ES8311 codec, an
ML307R 4G module, a microSD slot, keys and a vibration motor (per the upstream xiaozhi README).

Emulated as `--device xingzhi-abs-2.0` ([mod.rs](mod.rs), [device.toml](device.toml)), firmware
in [firmware.toml](firmware.toml): the ST7789, the ES8311 with its amplifier enable, the microSD
card on SPI, the vibration motor, the BOOT, volume and power keys, USB presence on GPIO 1. A
double click of BOOT switches xiaozhi from 4G to Wi-Fi.

## Summary

- SoC: ESP32-S3, 2 cores at 240 MHz; flash size unknown, PSRAM unknown. config.json has empty
  sdkconfig_append, so xiaozhi defaults apply (16 MB flash, octal PSRAM); sizes and module not
  confirmed by the vendor.
- Display: 1.54" 240x240 TFT LCD (ST7789, SPI)
- Audio: ES8311; mics: 1 x analog MEMS; duplex full, echo reference codec-internal

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| display | [ST7789](../../../../crates/chips/src/display/st7789) | SPI |
| modem | [ML307](../../../../crates/chips/src/radio/ml307) | UART (AT) |

Other parts: microSD slot (SPI2: CS 46, CLK 38, MOSI 40, MISO 39); vibration motor (GPIO 3)

## Links

- product (an 'ESP32S3 星智CUBE 2.0' page without specs; maybe this product): https://www.nologo.tech/product/esp32/esp32s3/esp32s3xingzhicube2.0/
- xiaozhi: [board nologo/xingzhi-abs-2.0](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/nologo/xingzhi-abs-2.0),
  its [README](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/nologo/xingzhi-abs-2.0/README.md),
  [es8311_audio_codec.h](https://github.com/78/xiaozhi-esp32/blob/main/main/audio/codecs/es8311_audio_codec.h)

## Looks

- keys: BOOT (GPIO 0), volume+ (GPIO 45), volume- (GPIO 2), power (GPIO 48 sense)
- battery: LiPo; voltage on ADC1_CH6 (GPIO 7), USB-in sense on ADC1_CH0 (GPIO 1)

## Known discrepancies

- The ML307R has no model here (the 4G build waits for it forever).
- The board is taken to be on USB (GPIO 1 reads 2.5 V, a guess within the firmware's window; the
  power latch on GPIO 47 does not switch it off); the battery ADC is not modelled.
- The amplifier is not named; the case's size and the keys' places are estimated.
- Known from the board code and the upstream README only (no schematic or listing): the module,
  memory sizes, mic, amplifier and charger are unverified.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 0 with console checks, 1 with a golden (recorded here); they reached 3 of 4 modelled parts, not ml307 ([coverage](../../../../docs/coverage.json)).
- E3: 2 unit tests.
- E1: 2 guesses marked in the code.
