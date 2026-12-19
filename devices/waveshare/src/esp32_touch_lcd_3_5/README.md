# Waveshare ESP32-Touch-LCD-3.5

ESP32 board with a 3.5" 320x480 IPS LCD (ST7796, SPI) display; audio: ES8311 + NS4150B.

Research records: `waveshare-esp32-touch-lcd-3.5` (fit poor). Emulated as `--device esp32-touch-lcd-3.5` ([mod.rs](mod.rs),
[device.toml](device.toml)): the classic ESP32-D0WDR2-V3, the ST7796 and the microSD card on one SPI
bus, the FT6336, the AXP2101, the TCA9554 (the resets, the amplifier's enable), the ES8311 with the
NS4150B, the PCF85063A, BOOT and PWR. Proven with Waveshare's factory firmware (its launcher) and
xiaozhi v2.6.0 (Wi-Fi setup screen; BOOT starts the audio test).

Known discrepancies: the glass is taken to be mirrored in X (the factory image draws with MADCTL
48h), as on Waveshare's other 3.5" boards; the AXP2101's start-up programming (ALDO1 on) and that
the PWR key also reaches GPIO36 are guesses; places along the case's edges are estimates.

## Summary

- SoC: ESP32-D0WDR2-V3, 2 cores at 240 MHz; 16 MB flash, 2 MB quad (in package) PSRAM. Classic ESP32 (Xtensa LX6) rev v3 with 2 MB in-package PSRAM. Rev1.1 schematic: W25Q128JVSIQ flash and an unpopulated ESP-PSRAM64H footprint (U4 'NC'); V1.2 schematic: XM25QH128DHIQT flash.
- Display: 3.5" 320x480 IPS LCD (ST7796, SPI); touch FT6336
- Audio: ES8311 + NS4150B; mics: 1 x analog MEMS; duplex full, echo reference codec-internal

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32](../../../../crates/soc/esp32) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| amp | [NS4150B](../../../../crates/chips/src/audio/ns4150b) | analog (GPIO enable) |
| display | [ST7796](../../../../crates/chips/src/display/st7796) | SPI |
| touch | [FT6336](../../../../crates/chips/src/touch/ft6336u) | I2C |
| power | [AXP2101](../../../../crates/chips/src/power/axp2101) | I2C |
| ioexp | [TCA9554](../../../../crates/chips/src/io_expander/tca9554) | I2C |
| rtc | [PCF85063A](../../../../crates/chips/src/rtc/pcf85063a) | I2C |

Other parts: W25Q128JVSIQ (Rev1.1) / XM25QH128DHIQT (V1.2) (16 MB SPI flash); CH343P (USB-UART bridge)

## Links

- firmware to test with: [firmware.toml](firmware.toml)
- product: https://www.waveshare.com/esp32-touch-lcd-3.5.htm
- wiki: https://www.waveshare.com/wiki/ESP32-Touch-LCD-3.5
- wiki: https://docs.waveshare.com/ESP32-Touch-LCD-3.5
- schematic: https://files.waveshare.com/wiki/ESP32-Touch-LCD-3.5/ESP32-Touch-LCD-3.5_Rev1.1.pdf
- schematic: https://files.waveshare.com/wiki/ESP32-Touch-LCD-3.5/ESP32-Touch-LCD-3.5_V1.2.pdf
- datasheet: https://files.waveshare.com/wiki/common/ST7796S_Datasheet.pdf
- firmware: [Waveshare demos (ESP-IDF/Arduino)](https://github.com/waveshareteam/ESP32-Touch-LCD-3.5)
- firmware: [xiaozhi config](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/waveshare/esp32-touch-lcd-3.5)
- sources: [docs.waveshare.com](https://docs.waveshare.com/ESP32-Touch-LCD-3.5/Resources-And-Documents)

## Looks

- black case 95.11 x 63.67 x 14.10 mm, visible 73.44 x 48.96 mm; bottom edge: PWR, RST, BOOT buttons, mic slit, microSD; right edge: USB-C; back: 2x20 header, 4 rubber feet; [dimensions](https://docs.waveshare.com/ESP32-Touch-LCD-3.5#dimensions)
- inputs: BOOT button (GPIO0); PWR button (AXP2101 PWRON, long press 6 s off); RESET button; capacitive touch FT6336
- battery: PH1.25/MX1.25 2-pin 3.7 V Li-po header (battery optional SKU)
- ports and extras: onboard antenna + IPEX (resistor select); TF card; USB-C via CH343P

## Confidence

high - Two schematic revisions read as text (Rev1.1, V1.2) and product spec table; parts agree. Speaker spec and mic part not given.

## Correctness

Evidence by [level](../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 2 proofs on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 2 with a golden recorded from the emulator; they reached 7 of 8 modelled parts, not ns4150b ([coverage](../../../../docs/coverage.json)).
- E3: 1 unit test.
- E1: 2 guesses marked in the code.
