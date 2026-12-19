# LILYGO T-Display-P4

ESP32-P4 board in two screen versions, TFT and AMOLED, with a camera. Wireless through an ESP32-C6-MINI-1U coprocessor (4 MB flash) over SDIO (esp-hosted).

The TFT version is emulated as `--device t-display-p4` ([mod.rs](mod.rs),
[device.toml](device.toml)): the HI8561 with its touch half (I2C 0x68, reset and interrupt
through the XL9535), the XL9535, ES8311, PCF8563 and BQ27220 on their two I2C buses, the microSD
socket (slot 0's IO MUX pins), and the ESP32-C6 on SD slot 1, whose enable is the XL9535's IO14
(`--coprocessor` with LILYGO's network-adapter image, [firmware.toml](firmware.toml)). Not
modelled: the AMOLED version, the backlight's level (GPIO 51 PWM), the camera, the IMU, the
haptics, LoRa and GPS.

## Summary

- SoC: ESP32-P4, 2 RISC-V cores at 360 MHz + LP core; 16 MB flash, 32 MB in-package PSRAM (per
  the LilyGO shop)
- Display: 4.05 (TFT) or 4.1 (AMOLED)" 540x1168 (TFT) / 568x1232 (AMOLED) (HI8561 (TFT) /
  RM69A10 (AMOLED), MIPI-DSI); touch GT9895 on AMOLED (Goodix); TFT touch in the HI8561 module
- Audio: ES8311 + NS4150B; mics: 1 x electret condenser microphone; duplex full, echo reference
  codec-internal
- Camera: OV2710

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-P4](../../../../crates/soc/esp32p4) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| amp | [NS4150B](../../../../crates/chips/src/audio/ns4150b) | analog (GPIO enable) |
| display | [HI8561](../../../../crates/chips/src/display/hi8561) | MIPI-DSI |
| display (alt) | [RM69A10](../../../../crates/chips/src/display/rm69a10) | MIPI-DSI |
| touch | [GT9895](../../../../crates/chips/src/touch/gt9895) | I2C |
| camera | [OV2710](../../../../crates/chips/src/camera/ov2710) | USB/DVP |
| power | [LGS4056](../../../../crates/chips/src/power/lgs4056) | none |
| power | [BQ27220](../../../../crates/chips/src/power/bq27220) | I2C |
| ioexp | [XL9535](../../../../crates/chips/src/io_expander/xl9535) | I2C |
| rtc | [PCF8563](../../../../crates/chips/src/rtc/pcf8563) | I2C |
| imu | [ICM-20948](../../../../crates/chips/src/motion/icm_20948) | I2C |

Other parts: AW86224AFCR (haptic driver); SD slot

## Links

- product: https://lilygo.cc/products/t-display-p4
- wiki and ESP-IDF examples: https://github.com/Xinyuan-LilyGO/T-Display-P4
- schematic: https://github.com/Xinyuan-LilyGO/T-Display-P4/tree/main/project
- pinout: https://github.com/Xinyuan-LilyGO/lilygo_device_driver/blob/main/src/device/t_display_p4/v1/config.h
- firmware sources: [LilygoBox](https://github.com/Xinyuan-LilyGO/lilygobox-espidf),
  [esp-claw edge_agent, board lilygo_t_display_p4_v1](https://github.com/espressif/esp-claw/tree/e410e9ebbdbde78e414691907456a61d4b6905f0/application/edge_agent/boards/lilygo/lilygo_t_display_p4_v1),
  [xiaozhi lilygo/t-display-p4](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/lilygo/t-display-p4)
  (no config.json), its [es8311_audio_codec.cc](https://github.com/78/xiaozhi-esp32/blob/main/main/audio/codecs/es8311_audio_codec.cc)

## Looks

- MMCX LoRa antenna jack; SD slot; 3D:
  [structure folder](https://github.com/Xinyuan-LilyGO/T-Display-P4/tree/main/structure)
  (H753.stp, K270.stp, PCB DXF)
- inputs: BOOT (GPIO 35); capacitive touch; IMU; vibration; optional keyboard board (TCA8418)
- battery: 1000 mAh TW504045 (doc in the repository); a 21700 on the keyboard board
- extras: LoRa SX1262 or LR2021 (Semtech); GPS L76K (Quectel)

## Known discrepancies

- The C6's enable reads high while the XL9535's IO14 is an input (the schematic's R26/C59 taken as a
  pull-up).
- The touch half's section layout beyond what LILYGO's drivers check is a guess (see the
  [chip](../../../../crates/chips/src/display/hi8561)).
- The expander's rails and the screen's reset are taken as on; so is the microSD's supply switch
  (an expander line).
- Unknown: the panel module's maker, the TFT touch controller, the speaker's rating; the 32 MB
  PSRAM comes from the shop listing only.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 6 proofs on 1 of 1 device ([firmware.toml](firmware.toml)), 6 with console checks, 6 with a golden (recorded here); they reached 6 of 6 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 2 unit tests.
- E1: 2 guesses marked in the code.
