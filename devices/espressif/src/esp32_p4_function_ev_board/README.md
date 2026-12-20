# Espressif ESP32-P4/P4X-Function-EV-Board

ESP32-P4 development board with a 7" 1024x600 MIPI-DSI LCD, an ESP32-C6 as Wi-Fi co-processor,
an ES8311 codec, Ethernet and an optional MIPI-CSI camera. The P4 board (chip rev v1.x, HW
v1.0-v1.5.2, end of life) and the P4X (chip rev v3.x, HW v1.6) are separate builds, chosen by
the IDF option CONFIG_ESP32P4_SELECTS_REV_LESS_V3.

Emulated as `--device esp32-p4-function-ev-board` ([mod.rs](mod.rs), [device.toml](device.toml)):
the SoC (silicon before v3), the BOOT key, the EK79007 panel, the GT911 of the LCD sub-board and
the ES8311 on I2C (GPIO 7/8), the SC2336 camera (I2C 0x30, RAW Bayer through the MIPI-CSI bridge
and ISP), and the ESP32-C6 on SD slot 1 (enable on GPIO 54). The C6 runs an ESP-Hosted slave
given with `--coprocessor`; Espressif publishes it as source only, built from esp-hosted-mcu's
`slave/`. Firmware: [firmware.toml](firmware.toml). The Brookesia chatbot provisions Wi-Fi only
through its own SoftAP (`ESP-AP-xxxx` and a web form), not through the touch panel.

## Summary

- SoC: ESP32-P4, chip-on-board with in-package PSRAM, 2 cores at 400 MHz; 16 MB SPI flash,
  32 MB PSRAM; Wi-Fi through ESP32-C6-MINI-1
- Display: 7.0" 1024x600 TFT LCD (EK79007AD (source driver/TCON) + EK73217BCGA (gate), MIPI-DSI);
  touch GT911
- Audio: ES8311 + NS4150B; mics: 1 x analog electret; duplex full, echo reference codec-internal
- Camera: optional 2MP MIPI-CSI module AS-AG638A32M2-50 (1/3-inch CMOS; BSP and xiaozhi support
  OV5647 and SC2336)

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-P4](../../../../crates/soc/esp32p4) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| amp | [NS4150B](../../../../crates/chips/src/audio/ns4150b) | analog (GPIO enable) |
| display | [EK79007](../../../../crates/chips/src/display/ek79007) | MIPI-DSI |
| touch | [GT911](../../../../crates/chips/src/touch/gt911) | I2C |
| camera | [OV5647](../../../../crates/chips/src/camera/ov5647) | MIPI-CSI |
| camera (alt) | [SC2336](../../../../crates/chips/src/camera/sc2336) | MIPI-CSI |
| radio | [ESP32-C6 (co-processor)](../../../../crates/soc/esp32c6) | SDIO (ESP-Hosted) |

Other parts: IP101GRI (Ethernet PHY); TPS2051C (USB power switch)

## Links

- user guides: [P4](https://docs.espressif.com/projects/esp-dev-kits/en/latest/esp32p4/esp32-p4-function-ev-board/user_guide.html),
  [P4X](https://docs.espressif.com/projects/esp-dev-kits/en/latest/esp32p4/esp32-p4x-function-ev-board/user_guide.html),
  [P4X ordering info](https://raw.githubusercontent.com/espressif/esp-dev-kits/master/docs/en/esp32-p4x-function-ev-board/ordering-info.inc)
- schematics: [main board v1.52](https://dl.espressif.com/dl/schematics/esp32-p4-function-ev-board-schematics_v1.52.pdf),
  [LCD sub-board](https://dl.espressif.com/dl/schematics/esp32-p4-function-ev-board-lcd-subboard-schematics.pdf)
- datasheets: [display](https://dl.espressif.com/dl/schematics/display_datasheet.pdf),
  [EK79007AD](https://dl.espressif.com/dl/schematics/display_driver_chip_EK79007AD_datasheet.pdf),
  [camera](https://dl.espressif.com/dl/schematics/camera_datasheet.pdf)
- source: [ESP-BSP](https://github.com/espressif/esp-bsp/tree/master/bsp/esp32_p4_function_ev_board),
  [esp-dev-kits examples](https://github.com/espressif/esp-dev-kits/tree/master/examples/esp32-p4-function-ev-board),
  [xiaozhi board (P4 and P4X)](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/espressif/esp32-p4-function-ev-board),
  [esp-brookesia boards](https://github.com/espressif/esp-brookesia/tree/master/hal/brookesia_hal_boards/boards/espressif)

## Looks

- bare board: [dimensions DXF](https://dl.espressif.com/dl/schematics/esp32-p4-function-ev-board-dimensions.dxf),
  [PDF](https://dl.espressif.com/dl/schematics/esp32-p4-function-ev-board-dimensions.pdf);
  v1.4: [DXF](https://dl.espressif.com/dl/schematics/esp32-p4-function-ev-board-v1.4-dimensions.dxf)
- inputs: GT911 touch on the 7" panel; keys BOOT and RESET
- battery: none (USB 5 V)

## Known discrepancies

- 32 MB PSRAM: the P4X ordering table says 32 MB; for the v1.5.2 P4 board the guide only says
  "supports up to 32 MB" (unverified for that board). The PSRAM bus type and the flash part are
  not checked.
- The camera module's datasheet does not name its sensor.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 3 proofs on 2 of 2 devices ([firmware.toml](firmware.toml)), 3 with console checks, 2 with a golden (recorded here); they reached 4 of 4 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 2 unit tests.
