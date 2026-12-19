# Otto Robot

ESP32-S3 biped robot with a 240x240 TFT LCD (ST7789, SPI) and four servos, on two PCBs with
different pins: the plain board and the CAM board with an optional camera.

Emulated as `--device otto-robot` (the plain board) and `--device otto-robot-cam` (the CAM board)
([mod.rs](mod.rs), [device.toml](device.toml)): the ST7789, the I2S microphone and amplifier
(separate ports on the plain board, one duplex port on the CAM board), BOOT, on the CAM board the
camera with its SCCB pull-ups on GPIO 15 and 16, by which the firmware tells the boards apart.
Pins from xiaozhi's board code. Firmware: [firmware.toml](firmware.toml).

## Summary

- SoC: ESP32-S3 on a plug-in module (ottoRobot V1.1; part not named), 2 cores at 240 MHz; 16 MB
  flash, PSRAM unknown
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

- product: https://oshwhub.com/txp666/ottorobot (no BOM; printable shell on MakerWorld)
- [xiaozhi board otto-robot](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/otto-robot):
  [config.h](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/otto-robot/config.h), [otto_robot.cc](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/otto-robot/otto_robot.cc), [README](https://github.com/78/xiaozhi-esp32/blob/main/main/boards/otto-robot/README.md)

## Looks

- biped robot, 4 servos (left and right leg and foot); power and charge port under the body;
  size not published
- inputs: BOOT (GPIO 0); servos: plain board legs 39/17, feet 38/18, hands 8/12; CAM board legs
  43/5, feet 44/6, hands 4/7
- battery: Li-ion on an ADC (plain: ADC2 CH3; CAM: ADC1 CH1)

## Known discrepancies

- The CAM board's camera is taken to be a GC2145 (it is sold with an OV2640, OV3660 or GC2145).
- The servos are not modelled (their PWM goes nowhere), nor the battery; the plain board is taken
  to be on USB and charging.
- The microphone, amplifier, module and PSRAM are unknown; 16 MB flash and octal PSRAM are only
  implied by the firmware (the camera needs PSRAM).
- The looks are estimated from xiaozhi's render.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 2 proofs on 2 of 2 devices ([firmware.toml](firmware.toml)), 2 with console checks, 2 with a golden (recorded here); they reached 4 of 4 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 2 guesses marked in the code.
