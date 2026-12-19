# Waveshare ESP32-S3-e-Paper-1.54

ESP32-S3 board with a 1.54" 200x200 e-paper (SSD1681, SPI) display; audio: ES8311 + NS4150B. 2 variants below.

Research records: `waveshare-esp32-s3-epaper-1.54--v2`, `waveshare-esp32-s3-epaper-1.54--v1` (fit ideal, poor). Emulated as `--device esp32-s3-epaper-1.54-v2` and `--device esp32-s3-epaper-1.54-v1` ([mod.rs](mod.rs), [device.toml](device.toml)). The factory image draws its test screen (clock, SHTC3 temperature and humidity, card and battery state; the battery level follows a script's `adc 4 <volts>`) and clears the glass for power-off on the PWR key; its microphone test hears the page through the ES8311. xiaozhi v2.6.0 (v2 and v1 builds) boots to Wi-Fi configuration on the e-paper and plays its prompt through the ES8311 and the NS4150B. The microSD slot is wired for SDMMC only and left out.

Related: V1 and V2 share pins, audio, panel, RTC and sensor; only the SoC changes.

## Common to all variants

- Display: 1.54" 200x200 e-paper (SSD1681, SPI)
- Audio: ES8311 + NS4150B; mics: 1 x analog MEMS; duplex full, echo reference codec-internal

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

Other parts: TF-07F (microSD (TF) slot, 1-bit SD)

## Links

- firmware to test with: [firmware.toml](firmware.toml)
- product: https://www.waveshare.com/esp32-s3-epaper-1.54.htm
- wiki: https://docs.waveshare.com/ESP32-S3-ePaper-1.54
- schematic: https://github.com/waveshareteam/ESP32-S3-ePaper-1.54/raw/main/04_Hardware/Schematics/ESP32-S3-Touch-ePaper-1.54-Schematic.pdf
- datasheet: https://files.waveshare.com/wiki/common/1.54inch_e-paper_V2_Datasheet.pdf
- firmware: [Waveshare demos (ESP-IDF/Arduino, V1 and V2 folders)](https://github.com/waveshareteam/ESP32-S3-ePaper-1.54)
- firmware: [xiaozhi config (build esp32-s3-epaper-1.54-v1)](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/waveshare/esp32-s3-epaper-1.54)
- sources: [docs.waveshare.com](https://docs.waveshare.com/ESP32-S3-ePaper-1.54/Resources-And-Documents), [web.archive.org](http://web.archive.org/web/20250914134928/https://www.waveshare.com/wiki/ESP32-S3-ePaper-1.54)

## Looks

- white case 39.8 x 53.0 x 16.9 mm, R4.5 corners; 27.8 x 27.8 mm e-paper window near the top (14.3 mm margin below); right side: BOOT (gear) and PWR buttons, microSD slot, LED hole; back: 2x6 female header; [dimensions](https://docs.waveshare.com/ESP32-S3-ePaper-1.54#dimensions)
- mechanical: [zip](https://github.com/waveshareteam/ESP32-S3-ePaper-1.54/blob/main/04_Hardware/Dimensions/ESP32-S3-ePaper-1.54.zip), [touch zip](https://github.com/waveshareteam/ESP32-S3-ePaper-1.54/blob/main/04_Hardware/Dimensions/ESP32-S3-touch-ePaper-1.54.zip)
- Waveshare ESP32-S3-e-Paper-1.54 V2: inputs: BOOT button; PWR button (battery latch, GPIO18 sense)
- Waveshare ESP32-S3-e-Paper-1.54 V2: battery: MX1.25 2-pin 3.7 V Li-po header (battery optional by SKU)
- Waveshare ESP32-S3-e-Paper-1.54 V1: inputs: BOOT button; PWR button (battery latch, GPIO18 sense)
- Waveshare ESP32-S3-e-Paper-1.54 V1: battery: MX1.25 2-pin 3.7 V Li-po header (battery optional by SKU)

## Confidence

Waveshare ESP32-S3-e-Paper-1.54 V2: high - Derived from the V1 record: the group-2 agent read both schematics; V2 differs only in the SoC (PICO-1-N8R8: 8 MB flash, 8 MB octal PSRAM), charger ISET and sleep current. MicroStation runs on this board today (boards/epaper-1in54-v2).; Waveshare ESP32-S3-e-Paper-1.54 V1: high - V1 schematic (Wayback copy of the 2025 file, U9 = ESP32-S3FH4R2) and current V2 schematic (U9 = ESP32-S3-PICO-1-N8R8) both read. V1 vs V2: SoC FH4R2 (4 MB flash, 2 MB quad PSRAM) -> PICO-1-N8R8 (8 MB flash, 8 MB octal PSRAM); charger ISET 82K -> 820K with a resistor table (charge-current change); two added RB521S-30 diodes and lower sleep current (Waveshare). Same pin map (repo BSP: V1/V2 vendor configs diff empty), same audio, panel, RTC, sensor. NO ES7210 on either version: one analog mic into ES8311, the census note claiming ES8311 + ES7210 on V2 is wrong (MicroStation's own BSP drives ES8311 only). Controller SSD1681 from the vendor command set/LUT layout (Waveshare's panel datasheet omits the IC name); panel maker unverified (often said Good Display GDEY0154D67, not confirmed). Touch SKU uses FT6336 per repo notes, not on the schematic BOM text. Speaker is included on board per docs; ohm/watts not given; mic part unlabeled.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 4 proofs on 2 of 2 devices ([firmware.toml](firmware.toml)), 1 with console checks, 4 with a golden recorded from the emulator; they reached 4 of 6 modelled parts, not eta6098, ns4150b ([coverage](../../../../docs/coverage.json)).
- E3: 2 unit tests.
