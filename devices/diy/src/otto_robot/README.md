# Otto Robot

ESP32-S3 board with a 240x240 TFT LCD (ST7789, SPI) display; audio: unnamed; camera: optional on the CAM board: OV2640, OV3660 or GC2145 (auto-detected over SCCB GPIO15/16).

Research records: `otto-robot` (fit partial). Emulated as `--device otto-robot` (the plain board) and `--device otto-robot-cam` (the CAM board)
([mod.rs](mod.rs), [device.toml](device.toml)): the ST7789, the I2S microphone and amplifier
(separate ports on the plain board, one duplex port on the CAM board), BOOT, on the CAM board the
camera with its SCCB pull-ups on GPIO 15 and 16. Proven with xiaozhi v2.6.0 (`otto-robot`, one
image for both): it tells the boards apart by GPIO 15 and 16, finds the GC2145 on the CAM board,
boots to the Wi-Fi configuration screen and plays its prompt; BOOT starts the audio test.

Known discrepancies: the CAM board's camera is taken to be a GC2145 (it is sold with an OV2640,
OV3660 or GC2145); the servos are not modelled (their PWM goes nowhere), nor the battery; the
plain board is taken to be on USB and charging; microphone and amplifier are unnamed; the looks
are estimated from xiaozhi's render.

## Summary

- SoC: ESP32-S3, in plug-in ESP32-S3 module (ottoRobot V1.1; part not named), 2 cores at 240 MHz; 16 MB flash, PSRAM unknown
- Display: 240x240 TFT LCD (ST7789, SPI)
- Audio: unnamed; mics: 1 x I2S; duplex full, echo reference software-only
- Camera: optional on the CAM board: OV2640, OV3660 or GC2145 (auto-detected over SCCB GPIO15/16)

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| mic | [I2S mic (part not named)](../../../../crates/chips/src/audio/i2s_mic) | I2S |
| display | [ST7789](../../../../crates/chips/src/display/st7789) | SPI |
| camera | [OV2640](../../../../crates/chips/src/camera/ov2640) | DVP |
| camera (alt) | [OV3660](../../../../crates/chips/src/camera/ov3660) | DVP |
| camera (alt) | [GC2145](../../../../crates/chips/src/camera/gc2145) | DVP |
| amp | [I2S amp (part not named)](../../../../crates/chips/src/audio/i2s_amp) | I2S |

## Links

- firmware images to test with: [firmware.toml](firmware.toml)
- product: https://oshwhub.com/txp666/ottorobot
- firmware: [xiaozhi board otto-robot](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/otto-robot)
- sources: [xiaozhi-esp32: otto-robot/config.h](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/otto-robot/config.h), [xiaozhi-esp32: otto-robot/otto_robot.cc](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/otto-robot/otto_robot.cc), [xiaozhi-esp32: otto-robot/README.md](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/otto-robot/README.md)

## Looks

- biped robot, 4 servos (left/right leg and foot); power/charge port under the body; printable shell on MakerWorld ([OSHWHub](https://oshwhub.com/txp666/ottorobot)); size not published
- inputs: BOOT button GPIO0; servos: no-camera board 6 (legs 39/17, feet 38/18, hands 8/12); camera board legs 43/5, feet 44/6, hands 4/7
- battery: Li-ion via ADC (no-camera: ADC2 CH3; camera: ADC1 CH1)

## Confidence

low - One census variant covers two PCBs (camera / no-camera) with different pins. Pins from code; mic/amp/module/PSRAM unknown, oshwhub page has no BOM. 16 MB flash / octal PSRAM only firmware-implied (the camera needs PSRAM).

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 2 proofs on 2 of 2 devices ([firmware.toml](firmware.toml)), 2 with console checks, 2 with a golden recorded from the emulator; they reached 4 of 4 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 2 guesses marked in the code.
