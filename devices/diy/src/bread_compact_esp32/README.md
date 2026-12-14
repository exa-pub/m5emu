# Bread Compact ESP32 DevKit (DIY breadboard)

ESP32 board with a 240x240 TFT LCD (ST7789, SPI) display; audio: unnamed. 2 variants below.

Research records: `diy-bread-compact-esp32--spi-lcd-st7789-ili9341-gc9a01`, `diy-bread-compact-esp32--oled-ssd1306-128x64-128x32` (fit poor). Not emulated yet.

## Common to all variants

- SoC: ESP32, 2 cores at 240 MHz; 4 MB flash, PSRAM unknown
- Audio: unnamed; mics: 1 x I2S; duplex full, echo reference software-only

## Variants

### SPI LCD (ST7789/ILI9341/GC9A01)

- Display: 240x240 TFT LCD (ST7789, SPI)

### OLED (SSD1306 128x64 / 128x32)

- Display: 128x64 OLED (SSD1306, I2C)

## Parts

| Function | Part | Bus | Only on |
| --- | --- | --- | --- |
| soc | [ESP32](../../../../crates/chips/src/soc/esp32) |  |  |
| mic | [I2S mic (part not named)](../../../../crates/chips/src/audio/i2s_mic) | I2S |  |
| display | [ST7789](../../../../crates/chips/src/display/st7789) | SPI | SPI LCD |
| amp | [I2S amp (part not named)](../../../../crates/chips/src/audio/i2s_amp) | I2S |  |
| display | [SSD1306](../../../../crates/chips/src/display/ssd1306) | I2C | OLED |

## Links

- firmware images to test with: [firmware.toml](firmware.toml)
- pinout: https://docs.xiaozhi.me/en/hardware/breadboard-esp32.html
- firmware: xiaozhi boards [bread-compact-esp32-lcd](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/bread-compact-esp32-lcd), [bread-compact-esp32 (+ -128x32 build)](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/bread-compact-esp32)
- sources: [xiaozhi-esp32: bread-compact-esp32-lcd/config.h](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/bread-compact-esp32-lcd/config.h), [xiaozhi-esp32: bread-compact-esp32/config.h](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/bread-compact-esp32/config.h), [xiaozhi-esp32: bread-compact-esp32/config.json](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/bread-compact-esp32/config.json)

## Looks (from the research only)

- SPI LCD (ST7789/ILI9341/GC9A01): inputs: BOOT button GPIO0; touch button GPIO5; ASR (external wake module) input GPIO19; LED GPIO2; MCP demo lamp GPIO18
- OLED (SSD1306 128x64 / 128x32): inputs: BOOT button GPIO0; touch button GPIO5; ASR (external wake module) input GPIO19; LED GPIO2; MCP demo lamp GPIO18

## Confidence

SPI LCD (ST7789/ILI9341/GC9A01): medium - Reference wiring, not a product: any classic ESP32 DevKit plus I2S mic and I2S amp modules. Pins and drivers verified from board code. flash 4 MB / no PSRAM is what the firmware (ESP32 sdkconfig defaults) and the xiaozhi guide assume, not a hardware fact. ML307_RX/TX pins are defined in config.h but the board class is WifiBoard: no cellular in this build (the census hint is wrong).; OLED (SSD1306 128x64 / 128x32): medium - Reference wiring, not a product: any classic ESP32 DevKit plus I2S mic and I2S amp modules. Pins and drivers verified from board code. flash 4 MB / no PSRAM is what the firmware (ESP32 sdkconfig defaults) and the xiaozhi guide assume, not a hardware fact. ML307_RX/TX pins are defined in config.h but the board class is WifiBoard: no cellular in this build (the census hint is wrong).
