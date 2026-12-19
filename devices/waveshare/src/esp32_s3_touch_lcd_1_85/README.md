# Waveshare ESP32-S3-Touch-LCD-1.85 / 1.85B / 1.85C

Emulated as `esp32-s3-touch-lcd-1.85b`, `esp32-s3-touch-lcd-1.85c` and `esp32-s3-touch-lcd-1.85`
(the plain 1.85). Parts on pins and wiring: [mod.rs](mod.rs); description and looks:
[device.toml](device.toml); official firmware: [firmware.toml](firmware.toml). The plain 1.85's
CST816 sits on an I2C bus of its own (GPIO 1, 3).

## Common to all variants

- SoC: ESP32-S3R8, 2 cores at 240 MHz; 16 MB flash, 8 MB octal PSRAM

## Variants

### 1.85B (ES7210+ES8311)

- Display: 1.85" 360x360 TFT LCD (ST77916, QSPI); touch CST816S
- Audio: ES8311 + ES7210 + NS4150B; mics: 2 x analog MEMS (part unlabeled); duplex full, echo
  reference board-loopback (ES7210 MIC3 from the codec's output, per the schematic;
  wired in the model); speaker in the case on pads, its spec not given

### 1.85C (ES7210+ES8311, round)

- Display: 1.85" 360x360 TFT LCD (ST77916, QSPI); touch CST816
- Audio: same as 1.85B

### 1.85 (no codec, I2S mic+amp)

- Display: 1.85" 360x360 IPS LCD (ST77916, QSPI); touch CST816
- Audio: PCM5101APWR + APA2068KAI-TRG; mics: 1 x MSM261S4030H0R (V1) / ICS-43434 (V2.1); duplex
  full, echo reference software-only

## Parts

| Function | Part | Bus | Only on |
| --- | --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S | 1.85B, 1.85C |
| codec | [ES7210](../../../../crates/chips/src/audio/es7210) | I2C + I2S/TDM | 1.85B, 1.85C |
| amp | [NS4150B](../../../../crates/chips/src/audio/ns4150b) | analog (GPIO enable) | 1.85B, 1.85C |
| display | [ST77916](../../../../crates/chips/src/display/st77916) | QSPI |  |
| touch | [CST816](../../../../crates/chips/src/touch/cst816) | I2C |  |
| power | [ETA6098](../../../../crates/chips/src/power/eta6098) | none |  |
| power | [BQ27220](../../../../crates/chips/src/power/bq27220) | I2C | 1.85B |
| rtc | [PCF85063A](../../../../crates/chips/src/rtc/pcf85063a) | I2C |  |
| imu | [QMI8658](../../../../crates/chips/src/motion/qmi8658) | I2C | 1.85B, 1.85 |
| ioexp | [TCA9554](../../../../crates/chips/src/io_expander/tca9554) | I2C | 1.85C, 1.85 |
| codec | [PCM5101A](../../../../crates/chips/src/audio/pcm5101a) | I2S | 1.85C, 1.85 |
| amp (alt) | [NS8002](../../../../crates/chips/src/audio/ns8002) | analog (GPIO enable) | 1.85C |
| mic (alt) | [ICS-43434](../../../../crates/chips/src/audio/ics_43434) | I2S | 1.85C, 1.85 |
| amp | [APA2068](../../../../crates/chips/src/audio/apa2068) | analog (GPIO enable) | 1.85 |
| mic | [MSM261S4030H0R](../../../../crates/chips/src/audio/msm261s4030h0r) | I2S | 1.85 |

Other parts (1.85B): ECJ23001, its maker and exact function unverified.

## Links

- product: https://www.waveshare.com/esp32-s3-touch-lcd-1.85b.htm
- product: https://www.waveshare.com/esp32-s3-touch-lcd-1.85c.htm
- product: https://www.waveshare.com/esp32-s3-touch-lcd-1.85.htm
- wiki: https://docs.waveshare.com/ESP32-S3-Touch-LCD-1.85B
- wiki: https://docs.waveshare.com/ESP32-S3-Touch-LCD-1.85C
- wiki: https://docs.waveshare.com/ESP32-S3-Touch-LCD-1.85
- schematic: https://github.com/waveshareteam/ESP32-S3-Touch-LCD-1.85B/raw/main/hardware/ESP32-S3-Touch-LCD-1.85B%20Rev1.1.pdf
- schematic: https://files.waveshare.com/wiki/ESP32-S3-Touch-LCD-1.85C/ESP32-S3-Touch-LCD-1.85C_V2.pdf
- schematic: https://files.waveshare.com/wiki/ESP32-S3-Touch-LCD-1.85C/ESP32-S3-Touch-LCD-1.85C-Schematic.pdf
- schematic: https://files.waveshare.com/wiki/ESP32-S3-Touch-LCD-1.85/ESP32-S3-Touch-LCD-1.85.pdf
- schematic: https://files.waveshare.com/wiki/ESP32-S3-Touch-LCD-1.85/ESP32-S3-Touch-LCD-1.85_V2.1.pdf
- firmware: Waveshare demos [1.85B](https://github.com/waveshareteam/ESP32-S3-Touch-LCD-1.85B), [1.85C](https://github.com/waveshareteam/ESP32-S3-Touch-LCD-1.85C), [1.85](https://github.com/waveshareteam/ESP32-S3-Touch-LCD-1.85)
- firmware: xiaozhi config [1.85b](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/waveshare/esp32-s3-touch-lcd-1.85b), [1.85c](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/waveshare/esp32-s3-touch-lcd-1.85c), [1.85](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/waveshare/esp32-s3-touch-lcd-1.85)
- firmware: [ESPHome (RealDeco, community)](https://github.com/RealDeco/xiaozhi-esphome/blob/main/devices/Waveshare/ESP32-S3-Touch-LCD-1.85C.yaml)

## Looks

- 1.85/1.85C: bare round board, glass dia. 55 mm, active dia. 45.68 mm; PWR/BOOT/RST left, USB-C
  bottom, microSD right; [dimensions](https://docs.waveshare.com/ESP32-S3-Touch-LCD-1.85C#dimensions);
  [1.85C-BOX PDF](https://github.com/waveshareteam/ESP32-S3-Touch-LCD-1.85C/blob/main/hardware/dimensions/ESP32-S3-Touch-LCD-1.85C-dimension.pdf)
- 1.85B: silver CNC aluminium badge dia. 61.6 x 14.6 mm, visible dia. 46.08 mm; edge: button,
  2 mic holes, USB-C; [dimensions](https://docs.waveshare.com/ESP32-S3-Touch-LCD-1.85B#dimensions)

## Known discrepancies

- Plain 1.85: the microphone is taken to be the V2.1 board's ICS-43434 on the right slot (the
  V1's MSM261S4030H0R answers alike); the APA2068 amplifier is taken as always on, and the power
  latch (GPIO 7) does not cut the supply.
- Not modelled: the 1.85B's PWR key (a power controller) and the SDMMC cards of the 1.85C and the
  plain 1.85.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 9 proofs on 3 of 3 devices ([firmware.toml](firmware.toml)), 5 with console checks, 9 with a golden (recorded here); they reached 10 of 13 modelled parts, not eta6098, ns4150b, sdcard ([coverage](../../../../docs/coverage.json)).
- E3: 2 unit tests.
- E1: 2 guesses marked in the code.
