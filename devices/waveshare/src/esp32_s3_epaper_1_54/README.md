# Waveshare ESP32-S3-e-Paper-1.54

Emulated as `esp32-s3-epaper-1.54-v2` and `esp32-s3-epaper-1.54-v1`. Parts on pins and wiring:
[mod.rs](mod.rs); description and looks: [device.toml](device.toml); official firmware:
[firmware.toml](firmware.toml).

V1 and V2 share the pin map (the BSP's V1 and V2 vendor configs do not differ), audio, panel, RTC
and sensor. V2 changes the SoC, the charger's ISET (82K to 820K, a different charge current), adds
two RB521S-30 diodes and draws less in sleep. The battery voltage is read on ADC channel 4 (a
script sets it with `adc 4 <volts>`).

## Common to all variants

- Display: 1.54" 200x200 e-paper (SSD1681, SPI); the controller is inferred from the command set
  and LUT layout (the panel datasheet does not name it), the panel maker is unverified (often said
  to be Good Display GDEY0154D67)
- Audio: ES8311 + NS4150B; mics: 1 x analog MEMS (part unlabeled); duplex full, echo reference
  codec-internal; no ES7210 on either version

## Variants

### Waveshare ESP32-S3-e-Paper-1.54 V2

- SoC: ESP32-S3, in ESP32-S3-PICO-1-N8R8, 2 cores at 240 MHz; 8 MB flash, 8 MB octal PSRAM

### Waveshare ESP32-S3-e-Paper-1.54 V1

- SoC: ESP32-S3FH4R2, 2 cores at 240 MHz; 4 MB flash, 2 MB quad PSRAM

## Parts

| Function | Part | Bus | Only on |
| --- | --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |  |
| amp | [NS4150B](../../../../crates/chips/src/audio/ns4150b) | analog (GPIO enable) |  |
| display | [SSD1681](../../../../crates/chips/src/display/ssd1681) | SPI |  |
| power | [ETA6098](../../../../crates/chips/src/power/eta6098) | none |  |
| rtc | [PCF85063A](../../../../crates/chips/src/rtc/pcf85063a) | I2C |  |
| sensor | [SHTC3](../../../../crates/chips/src/sensor/shtc3) | I2C |  |

Other parts: TF-07F (microSD (TF) slot, 1-bit SD). The touch SKU has an FT6336 per the repository's
notes; it is not on the schematic.

## Links

- product: https://www.waveshare.com/esp32-s3-epaper-1.54.htm
- wiki: https://docs.waveshare.com/ESP32-S3-ePaper-1.54
- schematic: https://github.com/waveshareteam/ESP32-S3-ePaper-1.54/raw/main/04_Hardware/Schematics/ESP32-S3-Touch-ePaper-1.54-Schematic.pdf
- datasheet: https://files.waveshare.com/wiki/common/1.54inch_e-paper_V2_Datasheet.pdf
- firmware: [Waveshare demos (ESP-IDF/Arduino, V1 and V2 folders)](https://github.com/waveshareteam/ESP32-S3-ePaper-1.54)
- firmware: [xiaozhi config (build esp32-s3-epaper-1.54-v1)](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/waveshare/esp32-s3-epaper-1.54)
- sources: [docs.waveshare.com](https://docs.waveshare.com/ESP32-S3-ePaper-1.54/Resources-And-Documents), [web.archive.org](http://web.archive.org/web/20250914134928/https://www.waveshare.com/wiki/ESP32-S3-ePaper-1.54)

## Looks

- white case 39.8 x 53.0 x 16.9 mm, R4.5 corners; 27.8 x 27.8 mm e-paper window near the top
  (14.3 mm margin below); right side: BOOT (gear) and PWR buttons, microSD slot, LED hole; back:
  2x6 female header; [dimensions](https://docs.waveshare.com/ESP32-S3-ePaper-1.54#dimensions)
- mechanical: [zip](https://github.com/waveshareteam/ESP32-S3-ePaper-1.54/blob/main/04_Hardware/Dimensions/ESP32-S3-ePaper-1.54.zip), [touch zip](https://github.com/waveshareteam/ESP32-S3-ePaper-1.54/blob/main/04_Hardware/Dimensions/ESP32-S3-touch-ePaper-1.54.zip)
- inputs (both): BOOT button; PWR button (battery latch, GPIO18 sense)
- battery (both): MX1.25 2-pin 3.7 V Li-po header (battery optional by SKU)
- speaker on the board per the docs; its impedance and power are not given

## Known discrepancies

- The microSD slot is wired for SDMMC only and is left out of the model.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 4 proofs on 2 of 2 devices ([firmware.toml](firmware.toml)), 1 with console checks, 4 with a golden (recorded here); they reached 4 of 6 modelled parts, not eta6098, ns4150b ([coverage](../../../../docs/coverage.json)).
- E3: 2 unit tests.
