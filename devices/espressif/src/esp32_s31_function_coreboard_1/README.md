# Espressif ESP32-S31-Function-CoreBoard-1

Espressif's ESP32-S31 development board without a display, with an ES8311 codec and NS4150B
amplifier, a Gigabit Ethernet PHY and an RGB LED.

Emulated as `--device esp32-s31-function-coreboard-1` ([mod.rs](mod.rs),
[device.toml](device.toml)): the SoC, the ES8311 on I2C and I2S and the WS2812 through the RMT.
Firmware: [firmware.toml](firmware.toml).

## Summary

- SoC: ESP32-S31, in ESP32-S31-WROOM-3-N16R16V, 2 cores at 320 MHz; 16 MB flash, 16 MB octal
  PSRAM
- Display: none
- Audio: ES8311 + NS4150B; mics: 1 x analog electret; duplex full, echo reference codec-internal

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S31](../../../../crates/soc/esp32s31) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| amp | [NS4150B](../../../../crates/chips/src/audio/ns4150b) | analog (GPIO enable) |

Other parts: YT8531DC (Gigabit Ethernet PHY); CP2102N-A02-GQFN28 (USB-UART bridge); WS2812 (RGB
LED, GPIO 60); TPS2051C (USB power switch)

## Links

- wiki: https://docs.espressif.com/projects/esp-dev-kits/en/latest/esp32s31/esp32-s31-function-coreboard-1/user_guide.html
- schematic: https://dl.espressif.com/schematics/esp32-s31-function-coreboard-1-schematics.pdf
- datasheet: https://documentation.espressif.com/esp32-s31-wroom-3_datasheet_en.pdf
- datasheet: https://documentation.espressif.com/esp32-s31_datasheet_en.pdf
- sources: [xiaozhi board](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/espressif/esp32-s31-function-coreboard-1)
  (preview, IDF >=6.1),
  [user_guide.rst](https://github.com/espressif/esp-dev-kits/blob/master/docs/en/esp32-s31-function-coreboard-1/user_guide.rst),
  [ESP Board Manager](https://components.espressif.com/components/espressif/esp_board_manager)

## Looks

- bare board: dimensions [DXF](https://dl.espressif.com/schematics/esp32-s31-function-coreboard-1-dimensions.dxf), [PDF](https://dl.espressif.com/schematics/esp32-s31-function-coreboard-1-dimensions.pdf)
- inputs: BOOT (GPIO 61, [xiaozhi config.h L23](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/boards/espressif/esp32-s31-function-coreboard-1/config.h#L23)), RESET
- battery: none (USB 5 V)

## Known discrepancies

- The NS4150B and the Ethernet PHY are not modelled.
- The module's ordering code is inferred: the guide's 16 MB flash and 16 MB PSRAM match only
  N16R16V in the WROOM-3 datasheet's table.
- The mic capsule's part is unknown.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 4 proofs on 1 of 1 device ([firmware.toml](firmware.toml)), 4 with console checks, 0 with a golden (recorded here); they reached 1 of 1 modelled part ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
