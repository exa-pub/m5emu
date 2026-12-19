# Waveshare ESP32-P4-Nano

ESP32-P4 board without a display; audio: ES8311 + NS4150B.

Research records: `waveshare-esp32-p4-nano` (fit good). Emulated with Waveshare's 10.1-DSI-TOUCH-A display, as xiaozhi builds for it, as `--device esp32-p4-nano-10.1-a` ([mod.rs](mod.rs), [device.toml](device.toml)): the display's JD9365 and GT911 and its backlight microcontroller ([waveshare_dsi_mcu](../../../../crates/chips/src/display/waveshare_dsi_mcu)), the ES8311, the C6 on SDIO. xiaozhi's v3 build reaches Wi-Fi configuration mode; Waveshare publishes no C6 image, and with a built ESP-Hosted 2.13.1 slave the host then runs short of internal DMA-capable RAM for its receive buffers. The Ethernet PHY is not modelled.

## Summary

- SoC: ESP32-P4NRW32X, 2 cores at 360 MHz; 16 MB flash, 32 MB in-package (stacked) PSRAM PSRAM; Wi-Fi co-processor ESP32-C6 (co-processor). Waveshare names the chip ESP32-P4NRW32 (4B/86 Panel docs) or ESP32-P4NRW32X (newer docs); xiaozhi ships separate esp32-p4 (CONFIG_ESP32P4_REV_MIN_100, rev < v3) and esp32-p4x builds, so both silicon revisions are in circulation. 32 MB PSRAM is stacked in the package. Flash GD25Q128ESIG (16 MB). 2 HP cores + 1 LP core.
- Display: none
- Audio: ES8311 + NS4150B; mics: 1 x analog MEMS; duplex full, echo reference codec-internal

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-P4](../../../../crates/soc/esp32p4) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| amp | [NS4150B](../../../../crates/chips/src/audio/ns4150b) | analog (GPIO enable) |
| radio | [ESP32-C6 (co-processor)](../../../../crates/soc/esp32c6) | SDIO (ESP-Hosted) |

Other parts: GD25Q128ESIG (16 MB QSPI NOR flash); IP101GRI (10/100 Ethernet PHY, RMII); CH343P (USB-UART bridge)

## Links

- firmware to test with: [firmware.toml](firmware.toml)
- product: https://www.waveshare.com/esp32-p4-nano.htm
- wiki: https://docs.waveshare.com/ESP32-P4-NANO
- wiki: https://www.waveshare.com/wiki/ESP32-P4-NANO
- schematic: https://files.waveshare.com/wiki/ESP32-P4-NANO/ESP32-P4-NANO-schematic.pdf
- firmware: [Waveshare ESP32-P4-Platform (shared P4 demos)](https://github.com/waveshareteam/ESP32-P4-Platform)
- firmware: [Waveshare ESP-IDF BSP esp32_p4_nano](https://github.com/waveshareteam/waveshare-ESP32-components/tree/master/bsp/esp32_p4_nano)
- firmware: [xiaozhi config](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/waveshare/esp32-p4-nano)
- sources: [docs.waveshare.com](https://docs.waveshare.com/ESP32-P4-NANO/Resources-And-Documents)
- firmware: [ESP32-P4-Platform factory (source)](https://github.com/waveshareteam/ESP32-P4-Platform/tree/main/examples/factory) (factory; firmware/README lists a wifi-eth-16 image for the Nano but none is published yet; build with config wifi-eth-16.defaults)

## Looks

- bare board, no case; [dimensions](https://docs.waveshare.com/ESP32-P4-NANO#dimensions); mechanical: [PDF/DXF/STEP zip](https://files.waveshare.com/wiki/ESP32-P4-NANO/ESP32-P4-Nano.zip)
- inputs: BOOT button (GPIO35); RESET button
- battery: none (rechargeable RTC backup battery header on the P4 VBAT)
- ports and extras: Co-processor module ESP32-C6-MINI-1-N4 (4 MB flash, PCB antenna); USB 2.0 HS OTG Type-A; TF card (SDIO 3.0); 2x13 GPIO headers

## Confidence

high - Schematic read as text: ES8311 (U10), one mic, NS4150B, IP101GRI, ESP32-C6-MINI-1-N4, GD25Q128ESIG confirmed. Silicon revision on current stock not verified (docs say P4NRW32X). Mic part unlabelled.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 1 with a golden recorded from the emulator; they reached 4 of 5 modelled parts, not sdcard ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
