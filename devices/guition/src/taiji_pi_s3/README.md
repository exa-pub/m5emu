# Taiji Pi ESP32-S3 (太极小派)

Guition's JC3636W518, an ESP32-S3 module with a round 1.8" 360x360 IPS touch LCD (ST77916, QSPI),
sold in batches with an I2S or a PDM microphone.

Emulated as `--device taiji-pi-s3` (I2S microphone) and `--device taiji-pi-s3-pdm` (PDM
microphone) ([mod.rs](mod.rs), [device.toml](device.toml)): the ST77916, the CST816S, a generic
I2S amplifier with its mute line and the microphone. Firmware: [firmware.toml](firmware.toml).

## Summary

- SoC: ESP32-S3R8, 2 cores at 240 MHz; 16 MB flash, 8 MB octal (in package) PSRAM
- Display: 1.8" 360x360 IPS LCD (ST77916, QSPI); touch CST816S (Hynitron), I2C 0x15
- Audio: unnamed; mics: 1 x I2S; duplex full, echo reference software-only

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| mic | [I2S mic (part not named)](../../../../crates/chips/src/audio/i2s_mic) | I2S |
| display | [ST77916](../../../../crates/chips/src/display/st77916) | QSPI |
| touch | [CST816](../../../../crates/chips/src/touch/cst816) | I2C |
| amp | [I2S amp (part not named)](../../../../crates/chips/src/audio/i2s_amp) | I2S |

Other parts: microSD (TF) (SD on GPIO 1-6 per moononournation's pin header)

## Links

- product: https://manuals.plus/ae/1005009369640971 (a wishiot JC3636W518C manual: ESP32-S3R8,
  8 MB PSRAM, 16 MB flash)
- pinout: https://github.com/moononournation/JC3636W518/blob/main/AviMp3Mjpeg/JC3636W518.h
- sources: [xiaozhi board taiji-pi-s3](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/taiji-pi-s3)
  (builds taiji-pi-s3, taiji-pi-s3-pdm),
  [clowrey ESPHome example for JC3636W518](https://github.com/clowrey/esphome-guition-360x360-jc3636w518),
  [kd8bxp's blog](https://kd8bxp.blogspot.com/2024/09) (ST77916 + CST816, I2S mic)

## Looks

- inputs: touch (a tap toggles chat in xiaozhi); BOOT

## Known discrepancies

- No schematic is published: the amplifier and microphone parts are unnamed (generic models stand
  in); the DAC, battery, charger, USB bridge and panel maker are unknown.
- The memory sizes come from a reseller's manual seen only as a search snippet.
- The panel is taken to be mounted half a turn, as xiaozhi's mirroring of both axes says.
- The microSD slot is not modelled.
- The module's size and the places are estimates.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 2 proofs on 2 of 2 devices ([firmware.toml](firmware.toml)), 2 with console checks, 2 with a golden (recorded here); they reached 2 of 2 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 2 guesses marked in the code.
