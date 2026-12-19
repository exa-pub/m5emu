# Waveshare ESP32-P4-WIFI6-Touch-LCD (3.4C/4B/4C/4.3/5/7/7B/8/10.1)

Emulated as `esp32-p4-wifi6-touch-lcd-4b` (P4 v1.x), `-3.4c`, `-4c`, `-4.3`, `-5`, `-7`, `-7b`,
`-8` and `-10.1`. Parts on pins and wiring: [mod.rs](mod.rs); description and looks:
[device.toml](device.toml); official firmware: [firmware.toml](firmware.toml).

The ESP32-C6 co-processor on SDIO runs ESP-Hosted: the 4B's own image, or for the other sizes,
whose image Waveshare does not publish, a slave built by a script (see firmware.toml).

## Summary

- SoC: ESP32-P4NRW32 (4B docs) / ESP32-P4NRW32X (newer docs), in ESP32-P4-Core, 2 cores at
  360 MHz; 32 MB flash, 32 MB stacked PSRAM; Wi-Fi co-processor ESP32-C6. Both silicon revisions
  are in circulation: xiaozhi ships esp32-p4 (rev < v3) and esp32-p4x builds. A GD25Q128ESIG
  footprint with duplicate designator U8 also appears on the 4B schematic.
- Display: 4.0" 720x720 IPS LCD (ST7703, MIPI-DSI); touch GT911
- Display options: 3.4" 800x800 (JD9365); 4.0" 720x720 (ST7703); 4.0" 720x720 (JD9365); 4.3"
  480x800 (ST7701); 5.0" 720x1280 (HX8394); 7.0" 720x1280 (ILI9881C); 7.0" 1024x600 (EK79007);
  8.0" 800x1280 (JD9365); 10.1" 800x1280 (JD9365)
- Audio: ES8311 + ES7210 + NS4150B; mics: 2 x analog MEMS; duplex full, echo reference
  board-loopback (ES7210 MIC3 from the codec's output, per the schematic; wired in the model)

Sizes other than the 4B: parts from the docs' feature lists and xiaozhi's drivers; their
schematics were not read.

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-P4](../../../../crates/soc/esp32p4) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| codec | [ES7210](../../../../crates/chips/src/audio/es7210) | I2C + I2S/TDM |
| amp | [NS4150B](../../../../crates/chips/src/audio/ns4150b) | analog (GPIO enable) |
| display | [ST7703](../../../../crates/chips/src/display/st7703) | MIPI-DSI |
| display (alt) | [ST7701S](../../../../crates/chips/src/display/st7701s) |  |
| display (alt) | [ILI9881C](../../../../crates/chips/src/display/ili9881c) |  |
| display (alt) | [EK79007](../../../../crates/chips/src/display/ek79007) |  |
| touch | [GT911](../../../../crates/chips/src/touch/gt911) | I2C |
| radio | [ESP32-C6 (co-processor)](../../../../crates/soc/esp32c6) | SDIO (ESP-Hosted) |

Other parts: GD25Q256EYIGR (32 MB QSPI NOR flash, 4B); IP101 (IP101GRI pinout; Ethernet PHY on
the 4B, RJ45 only with the 86 Panel bottom board); CH343P (USB-UART bridge)

## Links

- product: https://www.waveshare.com/esp32-p4-wifi6-touch-lcd-4b.htm
- wiki: https://docs.waveshare.com/ESP32-P4-WIFI6-Touch-LCD-4B
- wiki: https://docs.waveshare.com/ESP32-P4-WIFI6-Touch-LCD-X
- wiki: https://docs.waveshare.com/ESP32-P4-WIFI6-Touch-LCD-XC
- wiki: https://docs.waveshare.com/ESP32-P4-WIFI6-Touch-LCD-4.3
- wiki: https://docs.waveshare.com/ESP32-P4-WIFI6-Touch-LCD-5
- wiki: https://docs.waveshare.com/ESP32-P4-WIFI6-Touch-LCD-7B
- schematic: https://files.waveshare.com/wiki/ESP32-P4-WIFI6-Touch-LCD-4B/ESP32-P4-WIFI6-Touch-LCD-4B.pdf
- firmware: [Waveshare ESP32-P4-WIFI6-Touch-LCD-4B demos](https://github.com/waveshareteam/ESP32-P4-WIFI6-Touch-LCD-4B)
- firmware: [Waveshare ESP32-P4-WIFI6-Touch-LCD-X demos (7/8/10.1)](https://github.com/waveshareteam/ESP32-P4-WIFI6-Touch-LCD-X)
- firmware: [Waveshare ESP32-P4-WIFI6-Touch-LCD-XC demos (3.4C/4C)](https://github.com/waveshareteam/ESP32-P4-WIFI6-Touch-LCD-XC)
- firmware: [Waveshare ESP-IDF BSPs (esp32_p4_wifi6_touch_lcd_4b/_4_3/_5/_7b/_x/_xc)](https://github.com/waveshareteam/waveshare-ESP32-components/tree/master/bsp)
- firmware: [xiaozhi config](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/waveshare/esp32-p4-wifi6-touch-lcd)
- firmware: [xiaozhi fork config (older folder name)](https://github.com/Freenove/xiaozhi-esp32/tree/main/main/boards/waveshare-p4-wifi6-touch-lcd-xc)
- sources: [docs.waveshare.com](https://docs.waveshare.com/ESP32-P4-WIFI6-Touch-LCD-4B/Resources-And-Documents)

## Looks

- 4B: white 86-type panel 86.5 x 86.5 x 14 mm, visible 71.93 x 71.93 mm, right edge: 2 buttons
  and 2 USB-C; other sizes are open-frame boards (drawings on their wiki pages);
  [4B mechanical PDF](https://github.com/waveshareteam/ESP32-P4-WIFI6-Touch-LCD-4B/blob/main/hardware/mechanical/ESP32-P4-WIFI6-Touch-LCD-4B-Dimensions.pdf)
- inputs: BOOT button (GPIO35); RESET button; capacitive touch GT911
- battery: none on the 4B (rechargeable RTC backup battery header on the P4 VBAT)
- co-processor: ESP32-C6-MINI-1U-H8 on the 4B (U.FL antenna, 8 MB flash), ESP32-C6-MINI-1 on the
  other sizes per docs; USB 2.0 HS OTG; TF card (SDIO 3.0); 40-pin header on 4.3/5/3.4C/4C

## Known discrepancies

- The microSD's supply switch (GPIO 45) is taken as on.
- Which ES7210 input carries the loopback (MIC3 or MIC4) is not pinned down.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 14 proofs on 9 of 9 devices ([firmware.toml](firmware.toml)), 14 with console checks, 13 with a golden (recorded here); they reached 10 of 10 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 2 unit tests.
