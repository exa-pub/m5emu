# Movecall Moji

ESP32-S3 board with a 1.28" 240x240 TFT LCD (GC9A01, SPI) display; audio: ES8311 + NS4150B.

Research records: `movecall-moji-esp32s3` (fit good). Not emulated yet.

## Summary

- SoC: ESP32-S3, in ESP32-S3-WROOM-1-N16R8, 2 cores at 240 MHz; 16 MB flash, 8 MB octal PSRAM
- Display: 1.28" 240x240 TFT LCD (GC9A01, SPI)
- Audio: ES8311 + NS4150B; mics: 1 x AP2718AT; duplex full, echo reference codec-internal

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/chips/src/soc/esp32_s3) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| amp | [NS4150B](../../../../crates/chips/src/audio/ns4150b) | analog (GPIO enable) |
| mic | [AP2718AT](../../../../crates/chips/src/audio/ap2718at) | analog |
| display | [GC9A01](../../../../crates/chips/src/display/gc9a01) | SPI |

Other parts: status LED (GPIO21 (xiaozhi SingleLed); vendor page says one white indicator)

## Links

- product: https://oshwhub.com/movecall/moji-xiaozhi-ai-derivative-editi
- firmware: [xiaozhi board movecall/moji-esp32s3](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/movecall/moji-esp32s3)
- sources: [xiaozhi-esp32: moji-esp32s3/config.h](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/movecall/moji-esp32s3/config.h), [makerworld.com.cn](https://makerworld.com.cn/zh/@MoveCall)

## Looks (from the research only)

- inputs: BOOT button GPIO0

## Confidence

high - OSHWHub page names module, display and panel, codec, mic, amp, speaker. Power section names no parts (USB-C 5 V; whether a battery is fitted is unclear). Mic maker unknown.
