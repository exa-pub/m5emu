# Bread Compact ESP32 DevKit (DIY breadboard)

xiaozhi's breadboard reference wiring, not a product: any classic ESP32 DevKit with I2S
microphone and amplifier modules, a display, keys and a WS2812.

Emulated as `--device bread-compact-esp32` (0.96" 128x64 OLED), `bread-compact-esp32-128x32`
(0.91" OLED) and `bread-compact-esp32-lcd` (1.3" 7-pin ST7789) ([mod.rs](mod.rs),
[device.toml](device.toml)): the display, the INMP441 and MAX98357A on I2S, the WS2812, BOOT,
touch and ASR keys. Firmware: [firmware.toml](firmware.toml).

## Summary

- SoC: ESP32, 2 cores at 240 MHz; 4 MB flash, PSRAM unknown
- Display: 240x240 TFT LCD (ST7789, SPI; xiaozhi also builds for ILI9341 and GC9A01) or 128x64
  and 128x32 OLED (SSD1306, I2C)
- Audio: unnamed; mics: 1 x I2S; duplex full, echo reference software-only

## Parts

| Function | Part | Bus | Only on |
| --- | --- | --- | --- |
| soc | [ESP32](../../../../crates/soc/esp32) |  |  |
| mic | [I2S mic (part not named)](../../../../crates/chips/src/audio/i2s_mic) | I2S |  |
| display | [ST7789](../../../../crates/chips/src/display/st7789) | SPI | SPI LCD |
| amp | [I2S amp (part not named)](../../../../crates/chips/src/audio/i2s_amp) | I2S |  |
| display | [SSD1306](../../../../crates/chips/src/display/ssd1306) | I2C | OLED |

## Links

- pinout: https://docs.xiaozhi.me/en/hardware/breadboard-esp32.html
- xiaozhi boards:
  [bread-compact-esp32-lcd](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/bread-compact-esp32-lcd),
  [bread-compact-esp32](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/bread-compact-esp32)
  (also the -128x32 build)

## Looks

- inputs: BOOT key GPIO 0; touch key GPIO 5; ASR (external wake module) input GPIO 19; LED GPIO 2;
  MCP demo lamp GPIO 18

## Known discrepancies

- The lamp output and the 4G module are not modelled. config.h defines ML307 RX/TX pins, but the
  board class is a WifiBoard: these builds have no cellular.
- The dev board's module (and so the package) depends on the builder; 4 MB flash and no PSRAM
  are what the firmware (ESP32 sdkconfig defaults) and the xiaozhi guide assume, not a hardware
  fact.
- The breadboard layout is an estimate.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 9 proofs on 3 of 3 devices ([firmware.toml](firmware.toml)), 9 with console checks, 3 with a golden (recorded here); they reached 3 of 4 modelled parts, not max98357a ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
