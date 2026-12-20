# Nologo Xingzhi Metal 1.54-inch Wi-Fi (无名科技星智)

ESP32-S3 board in an aluminium case with a 1.54" 240x240 TFT LCD (ST7789, SPI); audio: ES8311.
Per xiaozhi's README it upgrades the 1.54" molded version: CST816 touch keys replace the
physical ones.

Emulated as `--device xingzhi-metal-1.54` ([mod.rs](mod.rs), [device.toml](device.toml)): the
ST7789, the ES8311 with its amplifier enable, the CST816D with the three touch keys below the
glass (reported as touches at (60, 600), (40, 600), (20, 600), as xiaozhi's `cst816x.cc` reads
them), the BOOT and power keys, USB presence on GPIO 1. Pins from xiaozhi's board code.
Firmware: [firmware.toml](firmware.toml).

## Summary

- SoC: ESP32-S3, 2 cores at 240 MHz; flash and PSRAM sizes unknown (xiaozhi's config.json keeps
  its defaults: 16 MB flash, octal PSRAM)
- Display: 1.54" 240x240 TFT LCD (ST7789, SPI)
- Audio: ES8311; mics: 1 x analog MEMS; duplex full, echo reference codec-internal

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| display | [ST7789](../../../../crates/chips/src/display/st7789) | SPI |
| touch | [CST816](../../../../crates/chips/src/touch/cst816) | I2C |

## Links

- product: https://www.nologo.tech/product/intelligence/ai_chatbot/xiaozhi_cnc/xiaozhi_cnc.html
- [xiaozhi board nologo/xingzhi-metal-1.54-wifi](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/nologo/xingzhi-metal-1.54-wifi) and its
  [README](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/nologo/xingzhi-metal-1.54-wifi/README.md);
  xiaozhi's [es8311_audio_codec.h](https://github.com/78/xiaozhi-esp32/blob/main/main/audio/codecs/es8311_audio_codec.h)

## Looks

- case: aluminium alloy ("铝合金款"); dimensions and port side not published
- inputs: BOOT (GPIO 0; a short press talks, a 5 s hold toggles Wi-Fi/4G per the product page);
  power key (GPIO 47 sense); three touch keys (left vol-, centre talk, right vol+) through the
  CST816 at I2C 0x15 (SDA 41, SCL 42)
- battery: LiPo; its voltage on ADC1_CH6 (GPIO 7), USB-in sense on ADC1_CH0 (GPIO 1)

## Known discrepancies

- The board is taken to be on USB (GPIO 1 reads 2.5 V, a guess within the firmware's window; the
  power latch on GPIO 48 does not switch it off); the battery ADC is not modelled.
- The amplifier is not named; the SoC module, memory sizes, microphone and charger are
  unverified.
- The case's size and the keys' places are estimated (no dimensions or drawing are published).
- Nologo's guide describes Wi-Fi and 4G modes, while this xiaozhi board is Wi-Fi only (no ML307
  pins): a 4G metal SKU with other firmware may exist.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 0 with console checks, 1 with a golden (recorded here); they reached 3 of 3 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 3 unit tests.
- E1: 2 guesses marked in the code.
