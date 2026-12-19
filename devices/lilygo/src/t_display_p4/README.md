# LILYGO T-Display-P4

ESP32-P4 board with a 4.05 (TFT) or 4.1 (AMOLED)" 540x1168 (TFT) / 568x1232 (AMOLED) AMOLED (HI8561 (TFT) / RM69A10 (AMOLED), MIPI-DSI) display; audio: ES8311 + NS4150B; camera: OV2710.

Research records: `lilygo-t-display-p4` (fit partial). The TFT version is emulated as `--device t-display-p4` ([mod.rs](mod.rs), [device.toml](device.toml)): the HI8561 on MIPI-DSI with its touch half (I2C 0x68, reset and interrupt through the XL9535), the XL9535, ES8311, PCF8563 and BQ27220 on their two I2C buses, the microSD socket (slot 0's IO MUX pins), and the ESP32-C6 on SD slot 1, whose enable is the XL9535's IO14 (`--coprocessor` with LILYGO's network-adapter image, [firmware.toml](firmware.toml)). Proven: the LilygoBox factory (welcome page, a tap to its home screen), esp-claw's edge_agent (the C6 up, its provisioning access point), LILYGO's xiaozhi 2.0.3 and LVGL touch test. Not modelled: the AMOLED version (RM69A10, GT9895), the backlight's level (GPIO 51 PWM), the camera, the IMU, the haptics, LoRa and GPS.

Known discrepancies: the C6's enable reads high while the expander's IO14 is an input (the schematic's R26/C59 read as a pull-up); the touch half's section layout beyond what LILYGO's drivers check is a guess (see the [chip](../../../../crates/chips/src/display/hi8561)); the expander's rails and the screen's reset are taken as on.

## Summary

- SoC: ESP32-P4, 2 cores at 360 MHz; 16 MB flash, 32 MB in-package (per LilyGO shop) PSRAM. Dual RISC-V 360 MHz + LP core. Wireless via ESP32-C6-MINI-1U coprocessor (4 MB flash) over SDIO (esp-hosted).
- Display: 4.05 (TFT) or 4.1 (AMOLED)" 540x1168 (TFT) / 568x1232 (AMOLED) AMOLED (HI8561 (TFT) / RM69A10 (AMOLED), MIPI-DSI); touch GT9895 on AMOLED (Goodix); TFT touch via HI8561 module (I2C), controller not separately named
- Audio: ES8311 + NS4150B; mics: 1 x electret condenser microphone; duplex full, echo reference codec-internal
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

Other parts: ICM20948 (9-axis IMU); AW86224AFCR (haptic driver); SD slot (SD card (SDMMC/SPI))

## Links

- product: https://lilygo.cc/products/t-display-p4
- wiki: https://github.com/Xinyuan-LilyGO/T-Display-P4
- schematic: https://github.com/Xinyuan-LilyGO/T-Display-P4/tree/main/project
- pinout: https://github.com/Xinyuan-LilyGO/lilygo_device_driver/blob/main/src/device/t_display_p4/v1/config.h
- firmware: [LilygoBox factory firmware](https://github.com/Xinyuan-LilyGO/lilygobox-espidf)
- firmware: [T-Display-P4 ESP-IDF examples](https://github.com/Xinyuan-LilyGO/T-Display-P4)
- firmware: [esp-claw edge_agent, board lilygo_t_display_p4_v1](https://github.com/espressif/esp-claw/tree/e410e9ebbdbde78e414691907456a61d4b6905f0/application/edge_agent/boards/lilygo/lilygo_t_display_p4_v1)
- firmware: [ESP32-C6 network adapter (LilygoBox v1.2.3 release)](https://github.com/Xinyuan-LilyGO/lilygobox-espidf/releases/tag/v1.2.3)
- firmware: [xiaozhi board lilygo/t-display-p4 (no config.json; not in Kconfig at census commit)](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/lilygo/t-display-p4)
- sources: [xiaozhi-esp32: codecs/es8311_audio_codec.cc](https://github.com/78/xiaozhi-esp32/blob/main/main/audio/codecs/es8311_audio_codec.cc)
- runnable images: [firmware.toml](firmware.toml)

## Looks

- screen options: 4.05" 540x1168 TFT (HI8561) or 4.1" 568x1232 AMOLED (RM69A10); MMCX LoRa antenna jack; SD slot
- 3D: [structure folder](https://github.com/Xinyuan-LilyGO/T-Display-P4/tree/main/structure) (H753.stp, K270.stp, PCB DXF)
- inputs: BOOT button (GPIO35); capacitive touch; IMU ICM20948; vibration (AW86224AFCR); optional keyboard board (TCA8418)
- battery: 1000 mAh TW504045 (doc in repo); 21700 on keyboard board
- ports and extras: LoRa SX1262 or LR2021 (Semtech); GPS L76K (Quectel)

## Confidence

high - Parts from the LilyGO V1.0 module table and shop listing. Panel module maker, TFT touch controller, speaker rating unknown. PSRAM 32 MB only from the shop listing.

## Known discrepancies

- The C6's enable reads high while the XL9535's IO14 is an input (the schematic's R26/C59 taken as a
  pull-up).
- The microSD's supply switch (an expander line) is taken as on.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 6 proofs on 1 of 1 device ([firmware.toml](firmware.toml)), 6 with console checks, 6 with a golden (recorded here); they reached 6 of 6 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 2 unit tests.
- E1: 2 guesses marked in the code.
