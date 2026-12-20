# CyberAI Vocat (赛博喵伴)

ESP32-S3 companion with a 360x360 TFT LCD (ST77916, QSPI) and CST816S touch; audio: ES8311 +
ES7210. Known from the board code and the contributor's README and
[pull request](https://github.com/78/xiaozhi-esp32/pull/2348); no product page, listing or
schematic.

Emulated as `--device cyber-vocat-v2.0` and `--device cyber-vocat-v2.1` ([mod.rs](mod.rs),
[device.toml](device.toml)): the ST77916, the CST816S, the ES8311 and ES7210, the BQ27220, the
accelerometer, the head touch, the power key and latch, the speaking LED. Firmware:
[firmware.toml](firmware.toml).

## Summary

- SoC: ESP32-S3, 2 cores at 240 MHz; 16 MB flash (partitions/v2/16m.csv), PSRAM "supported"
  (size not stated; the model keeps xiaozhi's octal PSRAM default)
- Display: 360x360 TFT LCD (ST77916, QSPI); touch CST816S, reset shared with the LCD
- Audio: ES8311 + ES7210; mics: ? x analog MEMS; duplex full, echo reference board-loopback
  (unverified: ES7210 MIC3 as xiaozhi's AUDIO_INPUT_REFERENCE and BoxAudioCodec read it, no
  schematic read; wired in the model)
- V2.0: QMI8658A IMU, a BOOT key, power key active low, optional USB UVC camera (EspVideo, off
  by default)
- V2.1: QMA6100P accelerometer (a stub), no BOOT key (GPIO 0 goes to the CH340 auto-download
  circuit), power key active high with a 200 ms power-off pulse on the hold line, pins moved
  (see [mod.rs](mod.rs))

## Parts

| Function | Part | Bus | Only on |
| --- | --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |  |
| codec | [ES7210](../../../../crates/chips/src/audio/es7210) | I2C + I2S/TDM |  |
| display | [ST77916](../../../../crates/chips/src/display/st77916) | QSPI |  |
| touch | [CST816](../../../../crates/chips/src/touch/cst816) | I2C |  |
| power | [BQ27220](../../../../crates/chips/src/power/bq27220) | I2C |  |
| modem | [ML307](../../../../crates/chips/src/radio/ml307) | UART (AT) |  |
| imu | [QMI8658](../../../../crates/chips/src/motion/qmi8658) | I2C | V2.0 |
| imu | [QMA6100P](../../../../crates/chips/src/motion/qma6100p) | I2C | V2.1 |

Other parts: microSD slot (not used by the board code), head touch sensor, speaking LED, optional
USB UVC camera on the native USB host, CH340 USB-UART bridge.

## Links

- READMEs: [v2.0](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/cyberai/cyber-vocat-v2.0/README.md),
  [v2.1](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/cyberai/cyber-vocat-v2.1/README.md)
- xiaozhi boards: [cyber-vocat-v2.0](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/cyberai/cyber-vocat-v2.0),
  [cyber-vocat-v2.1](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/cyberai/cyber-vocat-v2.1)

## Looks

- inputs: touch screen, head touch, power key; V2.0 also BOOT (SW1 on the power board), which
  toggles chat; on V2.1 the touch screen toggles chat
- battery: LiPo; charge and discharge status from the fuel gauge

## Known discrepancies

- The QMI8658's address is the second the driver tries (0x6B).
- The amplifier is unnamed and taken as switched by the PA line.
- The power latch is shown but does not cut the supply.
- The microSD slot and the ML307 footprint are not modelled.
- The shell's size and the places are estimates.
- Unverified: the PSRAM size, the display's size, the microphones' count and part, the amplifier,
  speaker, charger and fuel gauge parts.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 2 proofs on 2 of 2 devices ([firmware.toml](firmware.toml)), 2 with console checks, 2 with a golden (recorded here); they reached 7 of 7 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 1 guess marked in the code.
