# HU-087

ESP32-S3 board with a 128x64 OLED (SSD1306, I2C) display; audio: unnamed.

Research records: `hu-087` (fit partial). Not emulated yet.

## Summary

- SoC: ESP32-S3, 2 cores at 240 MHz; 16 MB flash, PSRAM unknown
- Display: 128x64 OLED (SSD1306, I2C)
- Audio: unnamed; mics: 1 x I2S; duplex full, echo reference software-only

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/chips/src/soc/esp32_s3) |  |
| mic | [I2S mic (part not named)](../../../../crates/chips/src/audio/i2s_mic) | I2S |
| display | [SSD1306](../../../../crates/chips/src/display/ssd1306) | I2C |
| amp | [I2S amp (part not named)](../../../../crates/chips/src/audio/i2s_amp) | I2S |

## Links

- firmware images to test with: [firmware.toml](firmware.toml)
- product: https://fr.aliexpress.com/item/1005010207331462.html
- firmware: [xiaozhi board hu-087](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/hu-087)
- sources: [xiaozhi-esp32: hu-087/config.h](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/hu-087/config.h), [xiaozhi-esp32: hu-087/hu_087_board.cc](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/hu-087/hu_087_board.cc), [xiaozhi-esp32: hu-087/README.md](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/hu-087/README.md)

## Looks (from the research only)

- inputs: touch button GPIO18 (click = chat, long press = volume up)
- battery: Li-ion (glued to the board; capacity not stated)

## Confidence

low - Code and README only; the AliExpress page did not render and no other source names the HU-087. Flashing needs a UART dongle on a header under the battery. Mic/amp parts, flash, PSRAM unknown (16 MB / octal only firmware-implied).
