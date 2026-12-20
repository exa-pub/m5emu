# Alientek ATK-DNESP32S3M

The DNESP32S3M is a mini system board (ATK-MWS3S N16R8 module, 160x80 LCD, TF, two USB-C) with no
audio. xiaozhi's board adds an ES8388, speaker, microphone, headphone jack and volume keys, which
sit on a carrier: Alientek's ESP32 AI Chat Robot (a base with those parts, and an LTE antenna on
the 4G photo) matches, but no document ties the xiaozhi config to it.

Emulated as `--device atk-dnesp32s3m` ([mod.rs](mod.rs), [device.toml](device.toml)): the board on
the Chat Robot carrier, with the 0.96" glass, the ES8388 with the amplifier enabled by GPIO 42
while the headphone detect reads high, BOOT and the volume keys. xiaozhi v2.6.0 has the board's
source (`alientek/atk-dnesp32s3m-wifi`, `-4g`) but no release build of it, and Alientek's
materials are behind Baidu pan links, so [firmware.toml](firmware.toml) builds that tag.

## Summary

- SoC: ESP32-S3R8 in the ATK-MWS3S N16R8 (Alientek module, ESP32-S3R8 + 16 MB flash; module
  photo), 2 cores at 240 MHz; 16 MB flash, 8 MB octal PSRAM
- Display: 160x80 TFT LCD (ST7789 per xiaozhi's driver, SPI)
- Audio: ES8388; mics: 1 x analog (the ES8388 has only analog inputs); duplex full, echo
  reference software-only
- 4G build: the same pins plus an ML307 (xiaozhi's Ml307Board) on UART TX GPIO 45 / RX GPIO 21

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| codec | [ES8388](../../../../crates/chips/src/audio/es8388) | I2C + I2S |
| display | [ST7789](../../../../crates/chips/src/display/st7789) | SPI |
| display (alt) | [ST7735](../../../../crates/chips/src/display/st7735s) | SPI |
| modem | [ML307](../../../../crates/chips/src/radio/ml307) | UART (AT) |

## Links

- product: https://www.openedv.com/docs/boards/esp32/ESP32S3M.html
- product: https://www.openedv.com/docs/boards/esp32/ATK-CHAT_ROBOT.html
- wiki: https://www.openedv.com/thread-349213-1-1.html
- wiki: https://www.openedv.com/thread-352045-1-1.html
- xiaozhi boards: [atk-dnesp32s3m-wifi](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/alientek/atk-dnesp32s3m-wifi), [atk-dnesp32s3m-4g](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/alientek/atk-dnesp32s3m-4g); the
  [pull request](https://github.com/78/xiaozhi-esp32/pull/538) that added them
- Baidu pan: [AI Chat Robot materials](https://pan.baidu.com/s/105qYoXGZSzQHU8ykuSi25Q),
  [DNESP32S3M materials (A盘)](https://pan.baidu.com/s/1U8Yf3EYqsFpm-hPGnAWKDw)
- [cnblogs article](https://www.cnblogs.com/zdyz/p/18715431)

## Looks

- inputs: BOOT (GPIO 0, push-to-talk in the Wi-Fi build), VOL_UP (GPIO 48), VOL_DN (GPIO 47),
  RESET; headphone-plug detect on GPIO 3; LED on GPIO 1
- TF card slot on the back of the DNESP32S3M

## Known discrepancies

- The glass is taken to be the usual ST7735S 80 x 160 module (xiaozhi drives it with the ST7789
  driver at the ST7735S's gap, offsets 1/26); the LCD's controller and size are unverified.
- The headphone jack's switch, the amplifier's part and the LED's kind are guesses; the
  microphone (ECM or analog MEMS) is unverified.
- The carrier's size and the places on it are estimates from Alientek's photos.
- The 4G build's ML307 is not modelled; the modem part is unverified.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 1 with a golden (recorded here); they reached 2 of 2 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
