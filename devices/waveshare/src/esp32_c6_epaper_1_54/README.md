# Waveshare ESP32-C6-e-Paper-1.54

Emulated as `esp32-c6-epaper-1.54`. Parts on pins and wiring: [mod.rs](mod.rs); description and
looks: [device.toml](device.toml); official firmware: [firmware.toml](firmware.toml).

## Summary

- SoC: ESP32-C6, 1 cores at 160 MHz; 16 MB flash, no PSRAM
- Display: 1.54" 200x200 e-paper (SSD1681, SPI; the controller is inferred from the 1.54inch
  e-Paper V2 panel and the SSD1681 commands of the board code, not named in the schematic; the
  FPC also routes touch nets, but no touch is sold)
- Audio: ES8311 + NS4150B; mics: 1 x analog MEMS; duplex full, echo reference codec-internal

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-C6](../../../../crates/soc/esp32c6) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| amp | [NS4150B](../../../../crates/chips/src/audio/ns4150b) | analog (GPIO enable) |
| display | [SSD1681](../../../../crates/chips/src/display/ssd1681) | SPI |
| power | [EA3036](../../../../crates/chips/src/power/ea3036) | none |
| power | [ETA6098](../../../../crates/chips/src/power/eta6098) | none |
| ioexp | [TCA9554](../../../../crates/chips/src/io_expander/tca9554) | I2C |
| rtc | [PCF85063A](../../../../crates/chips/src/rtc/pcf85063a) | I2C |
| sensor | [SHTC3](../../../../crates/chips/src/sensor/shtc3) | I2C |

Other parts: XM25QH128DHIQT (16 MB SPI flash); TF card slot (microSD over SPI, shared with the
LCD bus). The IO expander has no part number on the schematic: TCA9554 per the docs and xiaozhi.

## Links

- product: https://www.waveshare.com/esp32-c6-epaper-1.54.htm
- wiki: https://docs.waveshare.com/ESP32-C6-ePaper-1.54
- schematic: https://raw.githubusercontent.com/waveshareteam/ESP32-C6-ePaper-1.54/main/04_Schematic/ESP32-C6-ePaper-1.54-Schematic.pdf
- datasheet: https://files.waveshare.com/wiki/common/1.54inch_e-paper_V2_Datasheet.pdf
- firmware: [Waveshare demos and factory firmware (ESP-IDF/Arduino)](https://github.com/waveshareteam/ESP32-C6-ePaper-1.54)
- firmware: [xiaozhi config](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/waveshare/esp32-c6-epaper-1.54)

## Looks

- white case 39.8 x 53.0 x 16.9 mm, R4.5 corners; 27.8 x 27.8 mm e-paper window near the top (14.3
  mm margin below); right side: BOOT (gear) and PWR buttons, microSD slot, LED hole; back: 2x6
  female header; [dimensions](https://docs.waveshare.com/ESP32-C6-ePaper-1.54#dimensions)
- inputs: BOOT button; PWR button (BAT_KEY GPIO2)
- battery: MX1.25 2-pin 3.7 V Li-po header
- ports and extras: IEEE 802.15.4 (Zigbee 3.0 / Thread)

## Known discrepancies

- The LED is taken to light while EXIO4 is high.
- The latch does not cut the supply.
- Places along the case's edge are estimates.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 2 proofs on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 2 with a golden (recorded here); they reached 6 of 8 modelled parts, not eta6098, ns4150b ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
