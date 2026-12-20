# Waveshare ESP32-S3-Touch-LCD-1.54

Emulated as `esp32-s3-touch-lcd-1.54` and, without the touch panel, `esp32-s3-lcd-1.54` (one
product with touch and no-touch options, one schematic). Parts on pins and wiring:
[mod.rs](mod.rs); description and looks: [device.toml](device.toml); official firmware:
[firmware.toml](firmware.toml). The microSD card sits on the SD host with four data lines. The
board has no PMIC, RTC or IO expander.

## Summary

- SoC: ESP32-S3R8, 2 cores at 240 MHz; 16 MB flash, 8 MB octal PSRAM
- Display: 1.54" 240x240 IPS LCD (ST7789, SPI); touch CST816 (Hynitron; per the docs, driven by
  xiaozhi's cst816s driver, the exact suffix unverified)
- Audio: ES8311 + ES7210 + NS4150B; mics: 2 x analog MEMS; duplex full, echo reference
  board-loopback (ES7210 MIC3 from the codec's output, per the schematic; wired in the model);
  speaker on an MX1.25 header, its spec not given

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| codec | [ES7210](../../../../crates/chips/src/audio/es7210) | I2C + I2S/TDM |
| amp | [NS4150B](../../../../crates/chips/src/audio/ns4150b) | analog (GPIO enable) |
| display | [ST7789](../../../../crates/chips/src/display/st7789) | SPI |
| touch | [CST816](../../../../crates/chips/src/touch/cst816) | I2C |
| power | [ETA6098](../../../../crates/chips/src/power/eta6098) | none |
| imu | [QMI8658](../../../../crates/chips/src/motion/qmi8658) | I2C |

Other parts: W25Q128JVSIQ (16 MB SPI flash); TF card slot (SD 4-bit (SD_D0-D3, CMD, CLK))

## Links

- product: https://www.waveshare.com/esp32-s3-lcd-1.54.htm
- wiki: https://docs.waveshare.com/ESP32-S3-Touch-LCD-1.54
- schematic: https://files.waveshare.com/wiki/ESP32-S3-Touch-LCD-1.54/ESP32-S3-LCD-1.54-Schematic.pdf
- firmware: [Waveshare demos (Arduino/ESP-IDF)](https://github.com/waveshareteam/ESP32-S3-Touch-LCD-1.54)
- firmware: [xiaozhi config](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/waveshare/esp32-s3-touch-lcd-1.54)

## Looks

- white injection-moulded cube case 46 x 46 x 22.5 mm (R5.8 corners); top edge: 3 round buttons
  on 10 mm pitch (back label left to right: +/KEY, PWR, BOOT/-); left side: microSD slot and mic
  hole; bottom: USB-C (8.6 mm from the front) and a mic hole; back: 4 screws on 37 x 34 mm;
  28.12 x 28.12 mm LCD, 6.02 mm from the top and left of the 40.15 mm front face;
  [dimensions](https://docs.waveshare.com/ESP32-S3-Touch-LCD-1.54#dimensions)
- inputs: BOOT / KEY_MINUS button (GPIO0); KEY_PLUS button (GPIO4); PWR button (GPIO5, power
  latch BAT_EN GPIO2); capacitive touch (touch version); IMU QMI8658 (QST)
- battery: MX1.25 2-pin 3.7 V Li-po header; optional 1000 mAh battery

## Known discrepancies

- The battery voltage on GPIO1 is not modelled (a script's `adc 1 <volts>` sets it; without it
  xiaozhi warns of a low battery).

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 7 proofs on 2 of 2 devices ([firmware.toml](firmware.toml)), 5 with console checks, 4 with a golden (recorded here); they reached 6 of 8 modelled parts, not eta6098, ns4150b ([coverage](../../../../docs/coverage.json)).
- E3: 3 unit tests.
- E1: 1 guess marked in the code.
