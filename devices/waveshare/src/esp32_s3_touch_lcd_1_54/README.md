# Waveshare ESP32-S3-Touch-LCD-1.54

ESP32-S3 board with a 1.54" 240x240 IPS LCD (ST7789, SPI) display; audio: ES8311 + ES7210 + NS4150B.

Research records: `waveshare-esp32-s3-touch-lcd-1.54` (fit ideal). Emulated as `--device esp32-s3-touch-lcd-1.54` and, without the touch panel, `--device esp32-s3-lcd-1.54` ([mod.rs](mod.rs), [device.toml](device.toml)). The factory image (`01_factory`) boots to its pages and turns them with the + key, `06_esp-brookesia` to its launcher, xiaozhi v2.6.0 to Wi-Fi configuration with its prompt on the speaker, and the SD card test (`04_sd_card_test`) mounts the microSD card through the SD host with four data lines. Not modelled: the battery voltage on GPIO1 (a script's `adc 1 <volts>` sets it; xiaozhi warns of a low battery without it).

## Summary

- SoC: ESP32-S3R8, 2 cores at 240 MHz; 16 MB flash, 8 MB octal PSRAM
- Display: 1.54" 240x240 IPS LCD (ST7789, SPI); touch CST816 (Hynitron)
- Audio: ES8311 + ES7210 + NS4150B; mics: 2 x analog MEMS; duplex full, echo reference board-loopback (ES7210 MIC3 from the codec's output, per the schematic; wired in the model)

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

- firmware to test with: [firmware.toml](firmware.toml)
- product: https://www.waveshare.com/esp32-s3-lcd-1.54.htm
- wiki: https://docs.waveshare.com/ESP32-S3-Touch-LCD-1.54
- schematic: https://files.waveshare.com/wiki/ESP32-S3-Touch-LCD-1.54/ESP32-S3-LCD-1.54-Schematic.pdf
- firmware: [Waveshare demos (Arduino/ESP-IDF)](https://github.com/waveshareteam/ESP32-S3-Touch-LCD-1.54)
- firmware: [xiaozhi config](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/waveshare/esp32-s3-touch-lcd-1.54)

## Looks

- white injection-moulded cube case 46 x 46 x 22.5 mm (R5.8 corners); top edge: 3 round buttons on 10 mm pitch (back label left to right: +/KEY, PWR, BOOT/-); left side: microSD slot and mic hole; bottom: USB-C (8.6 mm from the front) and a mic hole; back: 4 screws on 37 x 34 mm; 28.12 x 28.12 mm LCD, 6.02 mm from the top and left of the 40.15 mm front face; [dimensions](https://docs.waveshare.com/ESP32-S3-Touch-LCD-1.54#dimensions)
- inputs: BOOT / KEY_MINUS button (GPIO0); KEY_PLUS button (GPIO4); PWR button (GPIO5, power latch BAT_EN GPIO2); capacitive touch (touch version); IMU QMI8658 (QST)
- battery: MX1.25 2-pin 3.7 V Li-po header; optional 1000 mAh battery

## Confidence

high - Schematic read (U1 ESP32-S3R8, U3 W25Q128JVSIQ, U4 QMI8658, U5 TMI3112H, U6 ETA6098, U7 ES8311, U8 ES7210, U9 NS4150B). Sold as ESP32-S3-LCD-1.54 with touch / no-touch options (one schematic). No PMIC, no RTC, no IO expander. Touch IC CST816 per docs (xiaozhi cst816s driver; exact suffix unverified). Speaker plugs into an MX1.25 header; spec not given.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 7 proofs on 2 of 2 devices ([firmware.toml](firmware.toml)), 5 with console checks, 4 with a golden recorded from the emulator; they reached 6 of 8 modelled parts, not eta6098, ns4150b ([coverage](../../../../docs/coverage.json)).
- E3: 3 unit tests.
- E1: 1 guess marked in the code.
