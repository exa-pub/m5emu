# Waveshare ESP32-S3-LCD-0.85

ESP32-S3 board with a 0.85" 128x128 TFT LCD (GC9107, SPI) display; audio: ES8311 + ES7210 + NS4150B.

Research records: `waveshare-esp32-s3-lcd-0.85` (fit ideal). Emulated as `--device esp32-s3-lcd-0.85` ([mod.rs](mod.rs),
[device.toml](device.toml)): the 128 × 128 panel on SPI, the ES8311 with the NS4150B, the ES7210,
the ring of eight WS2812s, the three keys, the latch and the microSD card on the SD host (four
data lines). Proven with Waveshare's factory firmware, its SD card test, and xiaozhi v2.6.0 (Wi-Fi
setup screen; BOOT starts the audio test).

Known discrepancies: which controller drives the glass is not known (the images drive it as an
ST7735, a GC9107 and an ST7789; it is modelled as an ST7735 whose window, half a turn round, is
the ESP32-C6-LCD-0.85's); the latch does not cut the supply.

## Summary

- SoC: ESP32-S3, in ESP32-S3-PICO-1-N8R8, 2 cores at 240 MHz; 8 MB flash, 8 MB octal PSRAM
- Display: 0.85" 128x128 TFT LCD (GC9107, SPI)
- Audio: ES8311 + ES7210 + NS4150B; mics: 2 x analog MEMS; duplex full, echo reference board-loopback (ES7210 MIC3 from the codec's output, per the schematic; wired in the model)

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| codec | [ES7210](../../../../crates/chips/src/audio/es7210) | I2C + I2S/TDM |
| amp | [NS4150B](../../../../crates/chips/src/audio/ns4150b) | analog (GPIO enable) |
| display | [GC9107](../../../../crates/chips/src/display/gc9107) | SPI |
| power | [ETA6098](../../../../crates/chips/src/power/eta6098) | none |

Other parts: XL-0807RGBC-WS2812B (8 addressable RGB LEDs (ring), GPIO48); TF-07F (microSD (TF) slot)

## Links

- firmware to test with: [firmware.toml](firmware.toml)
- product: https://www.waveshare.com/esp32-s3-lcd-0.85.htm
- wiki: https://docs.waveshare.com/ESP32-S3-LCD-0.85
- schematic: https://files.waveshare.com/wiki/ESP32-S3-LCD-0.85/ESP32-S3-LCD-0.85-Schematic.pdf
- datasheet: https://files.waveshare.com/wiki/common/XL-0807RGBC-WS2812B.pdf
- firmware: [Waveshare demos (ESP-IDF/Arduino)](https://github.com/waveshareteam/ESP32-S3-LCD-0.85)
- firmware: [xiaozhi config](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/waveshare/esp32-s3-lcd-0.85)
- sources: [docs.waveshare.com](https://docs.waveshare.com/ESP32-S3-LCD-0.85/Resources-And-Documents)

## Looks

- white cube case 46 x 46 x 22.5 mm, R5.8 corners; 0.85" LCD 16.21 mm wide behind a 32 x 32 mm window; top edge: 3 buttons (back label: +/KEY, PWR, BOOT/-); side: microSD slot and mic hole; USB-C at the bottom; [dimensions](https://docs.waveshare.com/ESP32-S3-LCD-0.85#dimensions)
- inputs: BOOT / MINUS button (GPIO0); PLUS button (GPIO4); PWR button (GPIO5)
- battery: MX1.25 2-pin 3.7 V Li-po header (1000 mAh battery optional)

## Confidence

high - Schematic read. Controller GC9107 per Waveshare docs/spec; xiaozhi drives it with the esp_lcd ST7789 driver (command-compatible), so the census hint ST7789 is the driver, not the chip. LCD1 is a 12-pin module without touch lines and no touch IC is on the schematic, although the docs say 'capacitive LCD' and xiaozhi config.h defines TOUCH pins (unused): touch treated as none. IMU nets appear in the GPIO table but no IMU part is on the schematic. Docs say 'external 8MB flash'; the PICO-1-N8R8 has it in-package. Mic part and speaker spec not given; no speaker listed in the package.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 6 proofs on 1 of 1 device ([firmware.toml](firmware.toml)), 5 with console checks, 3 with a golden recorded from the emulator; they reached 3 of 4 modelled parts, not ns4150b ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
