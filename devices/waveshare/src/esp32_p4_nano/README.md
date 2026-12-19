# Waveshare ESP32-P4-Nano

Emulated with Waveshare's 10.1-DSI-TOUCH-A display (JD9365, GT911 and a backlight
microcontroller, [waveshare_dsi_mcu](../../../../crates/chips/src/display/waveshare_dsi_mcu)), as
xiaozhi builds for it, as `esp32-p4-nano-10.1-a`. Parts on pins and wiring: [mod.rs](mod.rs);
description and looks: [device.toml](device.toml); official firmware: [firmware.toml](firmware.toml).
Waveshare publishes no C6 image; the C6 runs an ESP-Hosted slave built by a script.

## Summary

- SoC: ESP32-P4NRW32X per the docs (the silicon revision of current stock is not verified), 2 HP
  cores at 360 MHz + 1 LP core; 16 MB flash, 32 MB stacked PSRAM; Wi-Fi co-processor ESP32-C6
- Display: none
- Audio: ES8311 + NS4150B; mics: 1 x analog MEMS (part unlabelled); duplex full, echo reference
  codec-internal

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-P4](../../../../crates/soc/esp32p4) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| amp | [NS4150B](../../../../crates/chips/src/audio/ns4150b) | analog (GPIO enable) |
| radio | [ESP32-C6 (co-processor)](../../../../crates/soc/esp32c6) | SDIO (ESP-Hosted) |

Other parts: GD25Q128ESIG (16 MB QSPI NOR flash); IP101GRI (10/100 Ethernet PHY, RMII); CH343P
(USB-UART bridge)

## Links

- product: https://www.waveshare.com/esp32-p4-nano.htm
- wiki: https://docs.waveshare.com/ESP32-P4-NANO
- wiki: https://www.waveshare.com/wiki/ESP32-P4-NANO
- schematic: https://files.waveshare.com/wiki/ESP32-P4-NANO/ESP32-P4-NANO-schematic.pdf
- firmware: [Waveshare ESP32-P4-Platform (shared P4 demos)](https://github.com/waveshareteam/ESP32-P4-Platform)
- firmware: [Waveshare ESP-IDF BSP esp32_p4_nano](https://github.com/waveshareteam/waveshare-ESP32-components/tree/master/bsp/esp32_p4_nano)
- firmware: [xiaozhi config](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/waveshare/esp32-p4-nano)
- sources: [docs.waveshare.com](https://docs.waveshare.com/ESP32-P4-NANO/Resources-And-Documents)
- firmware: [ESP32-P4-Platform factory (source)](https://github.com/waveshareteam/ESP32-P4-Platform/tree/main/examples/factory)
  (its firmware/README lists a wifi-eth-16 image for the Nano, none is published yet; build with
  config wifi-eth-16.defaults)

## Looks

- bare board, no case; [dimensions](https://docs.waveshare.com/ESP32-P4-NANO#dimensions); mechanical: [PDF/DXF/STEP zip](https://files.waveshare.com/wiki/ESP32-P4-NANO/ESP32-P4-Nano.zip)
- inputs: BOOT button (GPIO35); RESET button
- battery: none (rechargeable RTC backup battery header on the P4 VBAT)
- ports and extras: co-processor module ESP32-C6-MINI-1-N4 (4 MB flash, PCB antenna); USB 2.0 HS OTG
  Type-A; TF card (SDIO 3.0); 2x13 GPIO headers

## Known discrepancies

- The Ethernet PHY is not modelled.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 1 with a golden (recorded here); they reached 4 of 5 modelled parts, not sdcard ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
