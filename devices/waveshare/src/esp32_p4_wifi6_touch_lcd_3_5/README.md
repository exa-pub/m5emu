# Waveshare ESP32-P4 Wi-Fi 6 Touch LCD 3.5

ESP32-P4 board with a 3.5" 320x480 IPS LCD (ST7796, SPI) display; audio: ES8311 + NS4150B; camera: OV5647.

Research records: `waveshare-esp32-p4-wifi6-touch-lcd-3.5` (fit good). Emulated as `--device esp32-p4-wifi6-touch-lcd-3.5` ([mod.rs](mod.rs), [device.toml](device.toml)): the P4 (v1.x, as the factory image requires), the ST7796 on GP-SPI2 fed by the AXI DMA, the FT6336, the ES8311 and the C6 on SDIO. The factory image (ESP-Hosted 1.x host) reaches its Brookesia home screen with the C6 running a built ESP-Hosted 1.4.7 slave; xiaozhi's v1.x build stops in ESP-Hosted's mempool as on the other v1.x boards. Not modelled: the AXP2101 (no firmware here uses it), the backlight's PWM, the OV5647.

## Summary

- SoC: ESP32-P4NRW32X, 2 cores at 360 MHz; 16 MB flash, 32 MB in-package (stacked) PSRAM PSRAM; Wi-Fi co-processor ESP32-C6 (co-processor). Waveshare names the chip ESP32-P4NRW32 (4B/86 Panel docs) or ESP32-P4NRW32X (newer docs); xiaozhi ships separate esp32-p4 (CONFIG_ESP32P4_REV_MIN_100, rev < v3) and esp32-p4x builds, so both silicon revisions are in circulation. 32 MB PSRAM is stacked in the package. Flash XM25QH128DHIQT (16 MB). 2 HP cores + 1 LP core.
- Display: 3.5" 320x480 IPS LCD (ST7796, SPI); touch FT6336
- Audio: ES8311 + NS4150B; mics: 1 x analog MEMS; duplex full, echo reference codec-internal
- Camera: OV5647

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-P4](../../../../crates/soc/esp32p4) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| amp | [NS4150B](../../../../crates/chips/src/audio/ns4150b) | analog (GPIO enable) |
| display | [ST7796](../../../../crates/chips/src/display/st7796) | SPI |
| touch | [FT6336](../../../../crates/chips/src/touch/ft6336u) | I2C |
| camera | [OV5647](../../../../crates/chips/src/camera/ov5647) | MIPI-CSI |
| power | [AXP2101](../../../../crates/chips/src/power/axp2101) | I2C |
| radio | [ESP32-C6 (co-processor)](../../../../crates/soc/esp32c6) | SDIO (ESP-Hosted) |

Other parts: XM25QH128DHIQT (16 MB QSPI NOR flash); CH343P (USB-UART bridge)

## Links

- firmware to test with: [firmware.toml](firmware.toml)
- product: https://www.waveshare.com/esp32-p4-wifi6-touch-lcd-3.5.htm
- wiki: https://docs.waveshare.com/ESP32-P4-WIFI6-Touch-LCD-3.5
- schematic: https://github.com/waveshareteam/ESP32-P4-WIFI6-Touch-LCD-3.5/raw/main/schematic/ESP32-P4-WIFI6-Touch-LCD-3.5-schematic.pdf
- firmware: [Waveshare demos (ESP-IDF)](https://github.com/waveshareteam/ESP32-P4-WIFI6-Touch-LCD-3.5)
- firmware: [Waveshare ESP-IDF BSP esp32_p4_wifi6_touch_lcd_3_5](https://github.com/waveshareteam/waveshare-ESP32-components/tree/master/bsp/esp32_p4_wifi6_touch_lcd_3_5)
- firmware: [xiaozhi config](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/waveshare/esp32-p4-wifi6-touch-lcd-3.5)
- sources: [docs.waveshare.com](https://docs.waveshare.com/ESP32-P4-WIFI6-Touch-LCD-3.5/Resources-And-Documents)

## Looks

- black case 95.11 x 63.67 x 14.10 mm, visible 73.44 x 48.96 mm; bottom edge: PWR, RST, BOOT buttons, mic slit, microSD; right edge: 2 USB-C (USB, UART); back: 2x20 header, OV5647 camera; [dimensions](https://docs.waveshare.com/ESP32-P4-WIFI6-Touch-LCD-3.5#dimensions)
- inputs: BOOT button (GPIO35); PWR button (AXP2101 PWRON); RESET button; capacitive touch FT6336
- battery: MX1.25 2-pin 3.7 V Li-po header (battery optional SKU)
- ports and extras: Co-processor is a bare ESP32-C6FH8 chip (8 MB in-package flash) on the board, not a module; onboard ceramic antenna + IPEX; USB 2.0 HS OTG Type-C; TF card (SDIO 3.0); 2.54 mm GPIO header

## Confidence

high - Schematic read as text: ES8311 (U10), single MIC1, NS4150B, AXP2101, ESP32-C6FH8, XM25QH128DHIQT; no ES7210. Display/touch parts from Waveshare spec table. Mic part unlabelled.

## Known discrepancies

- The microSD's supply switch (GPIO 45) is taken as on.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 2 proofs on 1 of 1 device ([firmware.toml](firmware.toml)), 2 with console checks, 2 with a golden (recorded here); they reached 3 of 4 modelled parts, not sdcard ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
