# ElectronBot

ESP32-S3 board with a 240x240 TFT LCD (GC9A01, SPI) display; audio: unnamed.

Research records: `electron-bot` (fit partial). Not emulated yet.

## Summary

- SoC: ESP32-S3, 2 cores at 240 MHz; 16 MB flash, PSRAM unknown
- Display: 240x240 TFT LCD (GC9A01, SPI)
- Audio: unnamed; mics: 1 x I2S; duplex full, echo reference software-only

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/chips/src/soc/esp32_s3) |  |
| mic | [I2S mic (part not named)](../../../../crates/chips/src/audio/i2s_mic) | I2S |
| display | [GC9A01](../../../../crates/chips/src/display/gc9a01) | SPI |
| amp | [I2S amp (part not named)](../../../../crates/chips/src/audio/i2s_amp) | I2S |

## Links

- firmware images to test with: [firmware.toml](firmware.toml)
- product: https://oshwhub.com/txp666/electronbot-ai
- firmware: [xiaozhi board electron-bot](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/electron-bot)
- sources: [xiaozhi-esp32: electron-bot/config.h](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/electron-bot/config.h), [xiaozhi-esp32: electron-bot/README.md](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/electron-bot/README.md)

## Looks

- desk robot, 6 DOF: arm pitch and roll x2, body rotation, head tilt (2 g servos); speaker in the head; power/charge port at the rear of the base ([OSHWHub](https://oshwhub.com/txp666/electronbot-ai)); size not published
- inputs: BOOT button GPIO0; 6 PWM servos: right pitch GPIO5, right roll GPIO4, left pitch GPIO7, left roll GPIO15, body GPIO6, head GPIO16
- battery: Li-ion (capacity not stated); ADC1 CH2 voltage sense

## Confidence

low - Board code only for audio/display; oshwhub page says only 'ESP32', PWM-driven servos, speaker in head, no BOM. Mic/amp parts, module, PSRAM and flash unknown (16 MB / octal PSRAM only firmware-implied).
