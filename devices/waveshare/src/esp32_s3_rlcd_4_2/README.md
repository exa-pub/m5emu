# Waveshare ESP32-S3-RLCD-4.2

Emulated as `esp32-s3-rlcd-4.2`. Parts on pins and wiring: [mod.rs](mod.rs); description and
looks: [device.toml](device.toml); official firmware: [firmware.toml](firmware.toml). The cell
voltage is read on GPIO4; a script sets it with `adc 4 <volts>`.

The LCD's FPC (FH35C-21S) carries TP_* lines and the GPIO table names a QMI8658C, but neither a
touch controller nor an IMU is on this schematic (they belong to the Touch-RLCD-4.2B): the model
has neither.

## Summary

- SoC: ESP32-S3R8, in ESP32-S3-WROOM-1-N16R8, 2 cores at 240 MHz; 16 MB flash, 8 MB octal PSRAM
- Display: 4.2" 400x300 RLCD (reflective) (ST7305, SPI); the ST7305 datasheet's title says
  264x320, so how the panel maps to the controller is unverified
- Audio: ES8311 + ES7210 + NS4150B; mics: 2 x analog MEMS (part unlabeled); duplex full, echo
  reference board-loopback (ES7210 MIC3 from the codec's output, per the schematic;
  wired in the model)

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

Other parts: ECJ23001-4FCBD6 (push-button power on/off controller, maker unknown); TF-07F (microSD
(TF) slot)

## Links

- product: https://www.waveshare.com/esp32-s3-rlcd-4.2.htm
- wiki: https://docs.waveshare.com/ESP32-S3-RLCD-4.2
- schematic: https://files.waveshare.com/wiki/ESP32-S3-RLCD-4.2/ESP32-S3-RLCD-4.2-schematic.pdf
- datasheet: https://files.waveshare.com/wiki/common/ST_7305_V0_2.pdf
- firmware: [Waveshare demos and factory firmware](https://github.com/waveshareteam/ESP32-S3-RLCD-4.2)
- firmware: [xiaozhi config](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/waveshare/esp32-s3-rlcd-4.2)
- sources: [docs.waveshare.com](https://docs.waveshare.com/ESP32-S3-RLCD-4.2/Resources-And-Documents)

## Looks

- open-frame board 92.5 x 69.1 mm, screen 84.8 x 63.6 mm; black back plate 92.5 x 70.1 mm with
  18650 holder, speaker grille and a fold-out 60 degree stand; 3 buttons on the bottom edge (10 mm
  pitch), USB-C on the side; [dimensions](https://docs.waveshare.com/ESP32-S3-RLCD-4.2#dimensions)
- mechanical: [V2 zip](https://github.com/waveshareteam/ESP32-S3-RLCD-4.2/blob/main/hardware/mechanical/ESP32-S3-RLCD-4.2/ESP32-S3-RLCD-4.2-V2.zip), [4.2B PDF](https://github.com/waveshareteam/ESP32-S3-RLCD-4.2/blob/main/hardware/mechanical/ESP32-S3-RLCD-4.2B/ESP32-S3-RLCD-4.2B.pdf), [4.2B STEP](https://github.com/waveshareteam/ESP32-S3-RLCD-4.2/blob/main/hardware/mechanical/ESP32-S3-RLCD-4.2B/ESP32-S3-RLCD-4_2B.stp)
- inputs: BOOT button; PWR button (ECJ23001 power-key controller); KEY user button
- battery: 18650 holder (battery optional); PH1.0 rechargeable RTC battery header

## Known discrepancies

- The microSD slot is wired for SDMMC only (R7 to GPIO17 not fitted) and is left out.
- The PWR key's power switch is drawn, not modelled.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 3 proofs on 1 of 1 device ([firmware.toml](firmware.toml)), 2 with console checks, 3 with a golden (recorded here); they reached 5 of 7 modelled parts, not eta6098, ns4150b ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
