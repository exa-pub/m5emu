# Espressif ESP32-P4/P4X-Function-EV-Board

ESP32-P4 board with a 7.0" 1024x600 TFT LCD (EK79007AD (source driver/TCON) + EK73217BCGA (gate), MIPI-DSI) display; audio: ES8311 + NS4150B; camera: optional 2MP MIPI-CSI module AS-AG638A32M2-50 (1/3-inch CMOS; BSP/xiaozhi support OV5647 and SC2336).

Research records: `espressif-esp32-p4-function-ev-board` (fit good). Emulated as `--device esp32-p4-function-ev-board` ([mod.rs](mod.rs), [device.toml](device.toml)): the SoC (silicon before v3), the BOOT key, the EK79007 panel, the GT911 of the LCD sub-board and the ES8311 on I2C (GPIO 7/8), and the ESP32-C6 on SD slot 1 (enable on GPIO 54), which runs an ESP-Hosted slave given with `--coprocessor` (Espressif publishes it as source only; built from esp-hosted-mcu's `slave/` it boots to its SDIO slave and serves the P4's ESP-Hosted host). The Brookesia chatbot draws on the panel on both chip revisions; it provisions Wi-Fi only through its own SoftAP (a phone joins `ESP-AP-xxxx` and fills in a web form, `examples/agent/chatbot/main/modules/wifi_provisioning.cpp`), not through the touch panel. With ESP-IDF v5.5's `wifi/getting_started/station` example built for the board (with esp_wifi_remote and esp-hosted-mcu v2.13.1's host component, ESP-Hosted's defaults for the Function EV board) the P4 joins the emulated access point through the C6 and gets its address by DHCP. The SC2336 camera module answers on the same I2C bus (0x30) and streams RAW Bayer frames through the P4's MIPI-CSI bridge and ISP: ESP-IDF v5.5's `mipi_isp_dsi` example shows the camera's picture on the panel, and the P4X chatbot opens it as `/dev/video0`.

## Summary

- SoC: ESP32-P4, in chip-on-board ESP32-P4 (in-package PSRAM) + 16 MB SPI flash; Wi-Fi via ESP32-C6-MINI-1, 2 cores at 400 MHz; 16 MB flash, 32 MB PSRAM; Wi-Fi co-processor ESP32-C6 (co-processor)
- Display: 7.0" 1024x600 TFT LCD (EK79007AD (source driver/TCON) + EK73217BCGA (gate), MIPI-DSI); touch GT911
- Audio: ES8311 + NS4150B; mics: 1 x analog electret; duplex full, echo reference codec-internal
- Camera: optional 2MP MIPI-CSI module AS-AG638A32M2-50 (1/3-inch CMOS; BSP/xiaozhi support OV5647 and SC2336)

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

- wiki: https://docs.espressif.com/projects/esp-dev-kits/en/latest/esp32p4/esp32-p4-function-ev-board/user_guide.html
- wiki: https://docs.espressif.com/projects/esp-dev-kits/en/latest/esp32p4/esp32-p4x-function-ev-board/user_guide.html
- schematic: https://dl.espressif.com/dl/schematics/esp32-p4-function-ev-board-schematics_v1.52.pdf
- schematic: https://dl.espressif.com/dl/schematics/esp32-p4-function-ev-board-lcd-subboard-schematics.pdf
- datasheet: https://dl.espressif.com/dl/schematics/display_datasheet.pdf
- datasheet: https://dl.espressif.com/dl/schematics/camera_datasheet.pdf
- firmware: [ESP-BSP esp32_p4_function_ev_board](https://github.com/espressif/esp-bsp/tree/master/bsp/esp32_p4_function_ev_board)
- firmware: [esp-dev-kits examples](https://github.com/espressif/esp-dev-kits/tree/master/examples/esp32-p4-function-ev-board)
- firmware: [xiaozhi board espressif/esp32-p4-function-ev-board (builds P4 and P4X)](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/espressif/esp32-p4-function-ev-board)
- firmware: [esp-brookesia boards esp32_p4_function_ev / esp32_p4x_function_ev](https://github.com/espressif/esp-brookesia/tree/master/hal/brookesia_hal_boards/boards/espressif)
- sources: [esp-dev-kits: esp32-p4-function-ev-board/user_guide.rst](https://github.com/espressif/esp-dev-kits/blob/master/docs/en/esp32-p4-function-ev-board/user_guide.rst), [dl.espressif.com](https://dl.espressif.com/dl/schematics/display_driver_chip_EK79007AD_datasheet.pdf), [raw.githubusercontent.com](https://raw.githubusercontent.com/espressif/esp-dev-kits/master/docs/en/esp32-p4x-function-ev-board/ordering-info.inc)
- runnable images: [firmware.toml](firmware.toml)

## Looks

- bare board: [dimensions DXF](https://dl.espressif.com/dl/schematics/esp32-p4-function-ev-board-dimensions.dxf), [PDF](https://dl.espressif.com/dl/schematics/esp32-p4-function-ev-board-dimensions.pdf); v1.4: [DXF](https://dl.espressif.com/dl/schematics/esp32-p4-function-ev-board-v1.4-dimensions.dxf)
- inputs: touch: GT911 (Goodix) - on 7-inch panel; button: BOOT, RESET
- battery: none (USB 5 V)

## Confidence

high - Audio, Wi-Fi co-processor, Ethernet, display and touch ICs confirmed from schematic, guide and datasheets. 32 MB PSRAM: P4X ordering table says 32 MB; for the v1.5.2 P4 board the guide only says 'supports up to 32 MB' (unverified for that board). PSRAM bus type and flash part not checked. Camera sensor inside the module is not named in its datasheet. P4 (chip rev v1.x, HW v1.0-v1.5.2, EOL) and P4X (chip rev v3.x, HW v1.6) are separate xiaozhi builds; IDF option CONFIG_ESP32P4_SELECTS_REV_LESS_V3 selects. Census hint camera=false is wrong: xiaozhi inits the MIPI-CSI camera.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 3 proofs on 2 of 2 devices ([firmware.toml](firmware.toml)), 3 with console checks, 2 with a golden recorded from the emulator; they reached 4 of 4 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 2 unit tests.
