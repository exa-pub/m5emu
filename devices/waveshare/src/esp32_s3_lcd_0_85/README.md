# Waveshare ESP32-S3-LCD-0.85

Emulated as `esp32-s3-lcd-0.85`. Parts on pins and wiring: [mod.rs](mod.rs); description and
looks: [device.toml](device.toml); official firmware: [firmware.toml](firmware.toml). The microSD
card sits on the SD host with four data lines.

The board has no touch: the LCD is a 12-pin module without touch lines and no touch controller is
on the schematic, although the docs say "capacitive LCD" and xiaozhi's `config.h` defines (unused)
touch pins. IMU nets appear in the GPIO table, but no IMU is on the schematic.

## Summary

- SoC: ESP32-S3, in ESP32-S3-PICO-1-N8R8, 2 cores at 240 MHz; 8 MB flash (in the package, where
  the docs say "external"), 8 MB octal PSRAM
- Display: 0.85" 128x128 TFT LCD (GC9107, SPI), the controller per Waveshare's docs
- Audio: ES8311 + ES7210 + NS4150B; mics: 2 x analog MEMS (part not given); duplex full, echo
  reference board-loopback (ES7210 MIC3 from the codec's output, per the schematic;
  wired in the model); no speaker in the package, its spec not given

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| codec | [ES7210](../../../../crates/chips/src/audio/es7210) | I2C + I2S/TDM |
| amp | [NS4150B](../../../../crates/chips/src/audio/ns4150b) | analog (GPIO enable) |
| display | [GC9107](../../../../crates/chips/src/display/gc9107) | SPI |
| power | [ETA6098](../../../../crates/chips/src/power/eta6098) | none |

Other parts: XL-0807RGBC-WS2812B (8 addressable RGB LEDs in a ring, GPIO48); TF-07F (microSD (TF)
slot)

## Links

- product: https://www.waveshare.com/esp32-s3-lcd-0.85.htm
- wiki: https://docs.waveshare.com/ESP32-S3-LCD-0.85
- schematic: https://files.waveshare.com/wiki/ESP32-S3-LCD-0.85/ESP32-S3-LCD-0.85-Schematic.pdf
- datasheet: https://files.waveshare.com/wiki/common/XL-0807RGBC-WS2812B.pdf
- firmware: [Waveshare demos (ESP-IDF/Arduino)](https://github.com/waveshareteam/ESP32-S3-LCD-0.85)
- firmware: [xiaozhi config](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/waveshare/esp32-s3-lcd-0.85)
- sources: [docs.waveshare.com](https://docs.waveshare.com/ESP32-S3-LCD-0.85/Resources-And-Documents)

## Looks

- white cube case 46 x 46 x 22.5 mm, R5.8 corners; 0.85" LCD 16.21 mm wide behind a 32 x 32 mm
  window; top edge: 3 buttons (back label: +/KEY, PWR, BOOT/-); side: microSD slot and mic hole;
  USB-C at the bottom; [dimensions](https://docs.waveshare.com/ESP32-S3-LCD-0.85#dimensions)
- inputs: BOOT / MINUS button (GPIO0); PLUS button (GPIO4); PWR button (GPIO5)
- battery: MX1.25 2-pin 3.7 V Li-po header (1000 mAh battery optional)

## Known discrepancies

- Which controller drives the glass is not known: the images drive it as an ST7735, a GC9107 and
  an ST7789. It is modelled as an ST7735 whose window, half a turn round, is the
  ESP32-C6-LCD-0.85's.
- The latch does not cut the supply.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 6 proofs on 1 of 1 device ([firmware.toml](firmware.toml)), 5 with console checks, 3 with a golden (recorded here); they reached 3 of 4 modelled parts, not ns4150b ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
