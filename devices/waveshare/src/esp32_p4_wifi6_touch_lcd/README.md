# Waveshare ESP32-P4-WIFI6-Touch-LCD (3.4C/4B/4C/4.3/5/7/7B/8/10.1)

ESP32-P4 board with a 4.0" 720x720 IPS LCD (ST7703, MIPI-DSI) display; audio: ES8311 + ES7210 + NS4150B.

Research records: `waveshare-esp32-p4-wifi6-touch-lcd` (fit good). The 4B is emulated as `--device esp32-p4-wifi6-touch-lcd-4b` ([mod.rs](mod.rs), [device.toml](device.toml)): the P4 (v1.x), the ST7703 panel on MIPI-DSI, the GT911, and the ESP32-C6 co-processor on SDIO, which runs the board's own `esp_hosted-3.0.10.bin` given with `--coprocessor`. The factory image loads to its home screen; Wi-Fi is joined as on the device, in Settings → WLAN: the C6 scans, finds the emulated access point, and after the passphrase is typed on the on-screen keyboard associates, and the P4 gets an address and the time through it. The XC and X sizes with v3 silicon are emulated as `esp32-p4-wifi6-touch-lcd-3.4c`, `-4c` (round JD9365 panels), `-7` (ILI9881C), `-8` and `-10.1` (JD9365): their factory images carry the ESP-Hosted 1.x host (`espressif/esp_hosted ^1.4.7` in the XC repository's `firmware/brookesia/components/board/idf_component.yml`, `1.4.*` for ESP-IDF v5.5 in the X repository's `docs/p4-c6-hosted-wifi.md`), and Waveshare publishes no C6 image for them, so their C6 runs an ESP-Hosted 1.4.7 slave built from the component registry's source (`firmware.toml`, `scripts/esp-hosted/build.sh`). With it they reach the Brookesia home screen (the 7", 8" and 10.1" in landscape, turned onto the portrait panel by the PPA), and the 3.4C joins Wi-Fi through Settings → WLAN as the 4B does. The 4.3" (`-4.3`, ST7701S on MIPI-DSI), 5" (`-5`, HX8394) and 7B (`-7b`, EK79007 1024 × 600) run xiaozhi's v3 builds: the 4.3" and 5" reach Wi-Fi configuration mode with their soft AP on the C6 (an ESP-Hosted 2.13.1 slave, built, as xiaozhi carries the 2.x host); the 7B initialises its panel and LVGL and then cannot allocate the buffer of its 180-degree software rotation, as xiaozhi does on the P4X Function EV board.

## Summary

- SoC: ESP32-P4NRW32 (4B docs) / ESP32-P4NRW32X (other sizes), in ESP32-P4-Core (Waveshare core: P4 + 32 MB NOR flash), 2 cores at 360 MHz; 32 MB flash, 32 MB in-package (stacked) PSRAM PSRAM; Wi-Fi co-processor ESP32-C6 (co-processor). Waveshare names the chip ESP32-P4NRW32 (4B/86 Panel docs) or ESP32-P4NRW32X (newer docs); xiaozhi ships separate esp32-p4 (CONFIG_ESP32P4_REV_MIN_100, rev < v3) and esp32-p4x builds, so both silicon revisions are in circulation. 32 MB PSRAM is stacked in the package. 4B flash: GD25Q256EYIGR (32 MB); a GD25Q128ESIG footprint with duplicate designator U8 also appears on the 4B schematic. All sizes: 32 MB PSRAM + 32 MB flash per Waveshare docs.
- Display: 4.0" 720x720 IPS LCD (ST7703, MIPI-DSI); touch GT911
- Display options: 3.4" 800x800 (JD9365); 4.0" 720x720 (ST7703); 4.0" 720x720 (JD9365); 4.3" 480x800 (ST7701); 5.0" 720x1280 (HX8394); 7.0" 720x1280 (ILI9881C); 7.0" 1024x600 (EK79007); 8.0" 800x1280 (JD9365); 10.1" 800x1280 (JD9365)
- Audio: ES8311 + ES7210 + NS4150B; mics: 2 x analog MEMS; duplex full, echo reference board-loopback (ES7210 MIC3 from the codec's output, per the schematic; wired in the model)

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

Other parts: GD25Q256EYIGR (32 MB QSPI NOR flash (4B)); IP101 (IP101GRI pinout) (Ethernet PHY (4B; RJ45 only with the 86 Panel bottom board)); CH343P (USB-UART bridge)

## Links

- firmware to test with: [firmware.toml](firmware.toml)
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

- 4B: white 86-type panel 86.5 x 86.5 x 14 mm, visible 71.93 x 71.93 mm, right edge: 2 buttons and 2 USB-C; other sizes are open-frame boards; drawings in the Dimensions section of each wiki page above
- mechanical: [4B PDF](https://github.com/waveshareteam/ESP32-P4-WIFI6-Touch-LCD-4B/blob/main/hardware/mechanical/ESP32-P4-WIFI6-Touch-LCD-4B-Dimensions.pdf)
- inputs: BOOT button (GPIO35); RESET button; capacitive touch GT911
- battery: none on the 4B (rechargeable RTC backup battery header on the P4 VBAT)
- ports and extras: Co-processor: ESP32-C6-MINI-1U-H8 on the 4B (U.FL antenna, 8 MB flash), ESP32-C6-MINI-1 on the other sizes per docs; USB 2.0 HS OTG; TF card (SDIO 3.0); 40-pin header on 4.3/5/3.4C/4C

## Confidence

high - 4B: schematic read as text, docs pinout table matches. Other sizes: medium (docs feature lists + xiaozhi drivers; schematics not read). Controller makers: Jadard (JD9365), Fitipower (EK79007) from vendor knowledge, not from Waveshare pages. ES7210 loopback channel (MIC3 vs MIC4) not pinned down.

## Known discrepancies

- The microSD's supply switch (GPIO 45) is taken as on.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 14 proofs on 9 of 9 devices ([firmware.toml](firmware.toml)), 14 with console checks, 13 with a golden (recorded here); they reached 10 of 10 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 2 unit tests.
