# Bread Compact ESP32 DevKit (DIY breadboard)

ESP32 board with a 240x240 TFT LCD (ST7789, SPI) display; audio: unnamed. 2 variants below.

Research records: `diy-bread-compact-esp32--spi-lcd-st7789-ili9341-gc9a01`, `diy-bread-compact-esp32--oled-ssd1306-128x64-128x32` (fit poor). Emulated as `--device bread-compact-esp32` (0.96" OLED), `bread-compact-esp32-128x32` (0.91"
OLED) and `bread-compact-esp32-lcd` (1.3" 7-pin ST7789) ([mod.rs](mod.rs), [device.toml](device.toml))
on the classic ESP32: the display, the INMP441 and MAX98357A on I2S, the WS2812, BOOT, touch and
ASR keys. Proven with xiaozhi v2.6.0 (`bread-compact-esp32`, `-esp32-128x32`, `-esp32-lcd`): each
boots to the Wi-Fi configuration screen and plays its prompt; BOOT starts the audio test.

Known discrepancies: the lamp output and the 4G module are not modelled; the dev board's module
(and so the package) depends on the builder; the breadboard layout is an estimate.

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
| soc | [ESP32](../../../../crates/soc/esp32) |  |  |
| mic | [I2S mic (part not named)](../../../../crates/chips/src/audio/i2s_mic) | I2S |  |
| display | [ST7789](../../../../crates/chips/src/display/st7789) | SPI | SPI LCD |
| amp | [I2S amp (part not named)](../../../../crates/chips/src/audio/i2s_amp) | I2S |  |
| display | [SSD1306](../../../../crates/chips/src/display/ssd1306) | I2C | OLED |

## Links

- firmware images to test with: [firmware.toml](firmware.toml)
- pinout: https://docs.xiaozhi.me/en/hardware/breadboard-esp32.html
- firmware: xiaozhi boards [bread-compact-esp32-lcd](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/bread-compact-esp32-lcd), [bread-compact-esp32 (+ -128x32 build)](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/bread-compact-esp32)
- sources: [xiaozhi-esp32: bread-compact-esp32-lcd/config.h](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/bread-compact-esp32-lcd/config.h), [xiaozhi-esp32: bread-compact-esp32/config.h](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/bread-compact-esp32/config.h), [xiaozhi-esp32: bread-compact-esp32/config.json](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/bread-compact-esp32/config.json)

## Looks

- SPI LCD (ST7789/ILI9341/GC9A01): inputs: BOOT button GPIO0; touch button GPIO5; ASR (external wake module) input GPIO19; LED GPIO2; MCP demo lamp GPIO18
- OLED (SSD1306 128x64 / 128x32): inputs: BOOT button GPIO0; touch button GPIO5; ASR (external wake module) input GPIO19; LED GPIO2; MCP demo lamp GPIO18

## Confidence

SPI LCD (ST7789/ILI9341/GC9A01): medium - Reference wiring, not a product: any classic ESP32 DevKit plus I2S mic and I2S amp modules. Pins and drivers verified from board code. flash 4 MB / no PSRAM is what the firmware (ESP32 sdkconfig defaults) and the xiaozhi guide assume, not a hardware fact. ML307_RX/TX pins are defined in config.h but the board class is WifiBoard: no cellular in this build (the census hint is wrong).; OLED (SSD1306 128x64 / 128x32): medium - Reference wiring, not a product: any classic ESP32 DevKit plus I2S mic and I2S amp modules. Pins and drivers verified from board code. flash 4 MB / no PSRAM is what the firmware (ESP32 sdkconfig defaults) and the xiaozhi guide assume, not a hardware fact. ML307_RX/TX pins are defined in config.h but the board class is WifiBoard: no cellular in this build (the census hint is wrong).

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 9 proofs on 3 of 3 devices ([firmware.toml](firmware.toml)), 9 with console checks, 3 with a golden recorded from the emulator; they reached 3 of 4 modelled parts, not max98357a ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
