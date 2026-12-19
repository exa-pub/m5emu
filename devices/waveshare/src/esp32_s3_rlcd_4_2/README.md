# Waveshare ESP32-S3-RLCD-4.2

ESP32-S3 board with a 4.2" 400x300 RLCD (reflective) (ST7305, SPI) display; audio: ES8311 + ES7210 + NS4150B.

Research records: `waveshare-esp32-s3-rlcd-4.2` (fit ideal). Emulated as `--device esp32-s3-rlcd-4.2` ([mod.rs](mod.rs), [device.toml](device.toml)). xiaozhi v2.6.0 boots to Wi-Fi configuration on the reflective glass and plays its prompt through the ES8311 and the NS4150B (it warns of a low battery: the cell voltage on GPIO4 is not modelled; a script's `adc 4 <volts>` sets it). The factory image draws its test screen: temperature and humidity from the SHTC3, and the BLE and Wi-Fi devices its scans find (the world's BLE peers, through the S3's own controller). The microSD slot is wired for SDMMC only (R7 to GPIO17 not fitted) and left out; the PWR key's power switch is drawn, not modelled.

## Summary

- SoC: ESP32-S3R8, in ESP32-S3-WROOM-1-N16R8, 2 cores at 240 MHz; 16 MB flash, 8 MB octal PSRAM
- Display: 4.2" 400x300 RLCD (reflective) (ST7305, SPI)
- Audio: ES8311 + ES7210 + NS4150B; mics: 2 x analog MEMS; duplex full, echo reference board-loopback (ES7210 MIC3 from the codec's output, per the schematic; wired in the model)

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| codec | [ES7210](../../../../crates/chips/src/audio/es7210) | I2C + I2S/TDM |
| amp | [NS4150B](../../../../crates/chips/src/audio/ns4150b) | analog (GPIO enable) |
| display | [ST7305](../../../../crates/chips/src/display/st7305) | SPI |
| power | [ETA6098](../../../../crates/chips/src/power/eta6098) | none |
| rtc | [PCF85063A](../../../../crates/chips/src/rtc/pcf85063a) | I2C |
| sensor | [SHTC3](../../../../crates/chips/src/sensor/shtc3) | I2C |

Other parts: ECJ23001-4FCBD6 (push-button power on/off controller); TF-07F (microSD (TF) slot)

## Links

- firmware to test with: [firmware.toml](firmware.toml)
- product: https://www.waveshare.com/esp32-s3-rlcd-4.2.htm
- wiki: https://docs.waveshare.com/ESP32-S3-RLCD-4.2
- schematic: https://files.waveshare.com/wiki/ESP32-S3-RLCD-4.2/ESP32-S3-RLCD-4.2-schematic.pdf
- datasheet: https://files.waveshare.com/wiki/common/ST_7305_V0_2.pdf
- firmware: [Waveshare demos and factory firmware](https://github.com/waveshareteam/ESP32-S3-RLCD-4.2)
- firmware: [xiaozhi config](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/waveshare/esp32-s3-rlcd-4.2)
- sources: [docs.waveshare.com](https://docs.waveshare.com/ESP32-S3-RLCD-4.2/Resources-And-Documents)

## Looks

- open-frame board 92.5 x 69.1 mm, screen 84.8 x 63.6 mm; black back plate 92.5 x 70.1 mm with 18650 holder, speaker grille and a fold-out 60 degree stand; 3 buttons on the bottom edge (10 mm pitch), USB-C on the side; [dimensions](https://docs.waveshare.com/ESP32-S3-RLCD-4.2#dimensions)
- mechanical: [V2 zip](https://github.com/waveshareteam/ESP32-S3-RLCD-4.2/blob/main/hardware/mechanical/ESP32-S3-RLCD-4.2/ESP32-S3-RLCD-4.2-V2.zip), [4.2B PDF](https://github.com/waveshareteam/ESP32-S3-RLCD-4.2/blob/main/hardware/mechanical/ESP32-S3-RLCD-4.2B/ESP32-S3-RLCD-4.2B.pdf), [4.2B STEP](https://github.com/waveshareteam/ESP32-S3-RLCD-4.2/blob/main/hardware/mechanical/ESP32-S3-RLCD-4.2B/ESP32-S3-RLCD-4_2B.stp)
- inputs: BOOT button; PWR button (ECJ23001 power-key controller); KEY user button
- battery: 18650 holder (battery optional); PH1.0 rechargeable RTC battery header

## Confidence

high - Schematic read (U9 ES8311, U10 ES7210, U12 NS4150B). Controller ST7305 (Sitronix) per Waveshare spec and linked datasheet; the datasheet title says 264x320 while the panel is 400x300, so how the panel maps to the controller is unverified. LCD FPC (FH35C-21S) carries TP_* lines and a QMI8658C label appears in the GPIO table, but neither a touch IC nor an IMU is on this schematic (they belong to the Touch-RLCD-4.2B variant): treated as absent. ECJ23001 maker unknown. Mic part unlabeled.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 3 proofs on 1 of 1 device ([firmware.toml](firmware.toml)), 2 with console checks, 3 with a golden recorded from the emulator; they reached 5 of 7 modelled parts, not eta6098, ns4150b ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
