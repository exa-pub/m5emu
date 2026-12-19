# Waveshare ESP32-C6-LCD-0.85

ESP32-C6 board with a 0.85" 128x128 IPS LCD (ST7735, SPI) display; audio: ES8311 + ES7210 + NS4150B.

Research records: `waveshare-esp32-c6-lcd-0.85` (fit poor).

`esp32-c6-lcd-0.85`: parts on pins and wiring in [mod.rs](mod.rs), the description and looks in
[device.toml](device.toml). Emulated: the factory test (its colour test, BOOT to the next page;
the ring of WS2812B through the RMT) and xiaozhi v2.6.0 (its configuration access point).

## Summary

- SoC: ESP32-C6FH8, 1 cores at 160 MHz; 8 MB flash, no PSRAM
- Display: 0.85" 128x128 IPS LCD (ST7735, SPI)
- Audio: ES8311 + ES7210 + NS4150B; mics: 2 x analog MEMS; duplex full, echo reference board-loopback (ES7210 MIC3 from the codec's output, per the schematic; wired in the model)

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-C6](../../../../crates/soc/esp32c6) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| codec | [ES7210](../../../../crates/chips/src/audio/es7210) | I2C + I2S/TDM |
| amp | [NS4150B](../../../../crates/chips/src/audio/ns4150b) | analog (GPIO enable) |
| display | [ST7735](../../../../crates/chips/src/display/st7735s) | SPI |
| power | [ETA6098](../../../../crates/chips/src/power/eta6098) | none |

Other parts: XL-0807RGBC-WS2812B (8x addressable RGB LED ring); ECJ23001-4FCBD6 (power-key latch (soft power switch, KEY/OUT pins)); TF card slot (microSD over SPI (shared with LCD bus))

## Links

- firmware to test with: [firmware.toml](firmware.toml)
- product: https://www.waveshare.com/esp32-c6-lcd-0.85.htm
- wiki: https://docs.waveshare.com/ESP32-C6-LCD-0.85
- schematic: https://raw.githubusercontent.com/waveshareteam/ESP32-C6-LCD-0.85/main/hardware/schematics/ESP32-C6-LCD-0.85-Schematics.pdf
- firmware: [Waveshare demos and factory firmware (ESP-IDF/Arduino)](https://github.com/waveshareteam/ESP32-C6-LCD-0.85)
- firmware: [xiaozhi config](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/waveshare/esp32-c6-lcd-0.85)

## Looks

- white cube case 46 x 46 x 22.5 mm, R5.8 corners; 0.85" LCD 16.21 mm wide behind a 32 x 32 mm window; top edge: 3 buttons (back label: +/KEY, PWR, BOOT/-); side: microSD slot and mic hole; USB-C at the bottom; same enclosure as the ESP32-S3-LCD-0.85; [dimensions](https://docs.waveshare.com/ESP32-C6-LCD-0.85#dimensions)
- inputs: BOOT button; PLUS button (GPIO18); PWR button (power latch)
- battery: MX1.25 2-pin 3.7 V Li-po header
- ports and extras: IEEE 802.15.4 (Zigbee 3.0 / Thread); onboard antenna

## Confidence

high - Schematic read: U1 ESP32-C6FH8 (8 MB in-package flash), U5 ES8311, U6 ES7210 (0x40), U7 NS4150B, U3 ETA6098, U4 TMI3112H, MIC1/MIC2 unlabeled. Display controller ST7735 per docs and product page; xiaozhi drives it with the ST7789 panel driver. No IMU fitted although the pin table names IMU on the I2C bus. Speaker spec not given.

## Known discrepancies

- The ST7735 is taken as strapped for 132 x 132 with the glass at (2, 3), mounted half a turn
  round (both firmware images draw upright and whole that way).
- The board runs as on USB: the PWR key (the cell's latch) changes nothing; the cell reads 3.9 V.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 2 proofs on 1 of 1 device ([firmware.toml](firmware.toml)), 2 with console checks, 2 with a golden recorded from the emulator; they reached 4 of 6 modelled parts, not eta6098, ns4150b ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
