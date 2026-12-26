# Waveshare ESP32-P4-WIFI6-Touch-LCD (3.4C/4B/4C/4.3/5/7/7B/8/10.1)

Emulated as `esp32-p4-wifi6-touch-lcd-4b` (P4 v1.x), `-3.4c`, `-4c`, `-4.3`, `-5`, `-7`, `-7b`,
`-8` and `-10.1`. Parts on pins, wiring, description and looks:
[device.toml](device.toml) ([Wiring](#wiring)); official firmware: [firmware.toml](firmware.toml).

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

Sizes other than the 4B: parts from the docs' feature lists and xiaozhi's drivers; of their
schematics only the echo reference was read (the same divider on all).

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
- schematics: [4B](https://files.waveshare.com/wiki/ESP32-P4-WIFI6-Touch-LCD-4B/ESP32-P4-WIFI6-Touch-LCD-4B.pdf),
  [3.4C, 4C](https://files.waveshare.com/wiki/ESP32-P4-WIFI6-Touch-LCD-XC/ESP32-P4-WIFI6-Touch-LCD-XC-Schematic.pdf),
  [4.3](https://files.waveshare.com/wiki/ESP32-P4-WIFI6-Touch-LCD-4.3/ESP32-P4-WIFI6-Touch-LCD-4.3-schematic.pdf),
  [5](https://files.waveshare.com/wiki/ESP32-P4-WIFI6-Touch-LCD-5/ESP32-P4-WIFI6-Touch-LCD-5-Schematic.pdf),
  [7B](https://files.waveshare.com/wiki/ESP32-P4-WIFI6-Touch-LCD-7B/ESP32-P4-WIFI6-Touch-LCD-7B.pdf),
  [7, 8, 10.1](https://files.waveshare.com/wiki/ESP32-P4-WIFI6-Touch-LCD-X/ESP32-P4-WIFI6-Touch-LCD-X-Schematic.pdf)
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
- inputs: BOOT button (GPIO35); RESET button
- battery: none on the 4B (rechargeable RTC backup battery header on the P4 VBAT)
- co-processor: ESP32-C6-MINI-1U-H8 on the 4B (U.FL antenna, 8 MB flash), ESP32-C6-MINI-1 on the
  other sizes per docs; USB 2.0 HS OTG; TF card (SDIO 3.0); 40-pin header on 4.3/5/3.4C/4C

## Known discrepancies

- The microSD's supply switch (GPIO 45) is taken as on.
- Which ES7210 input carries the loopback (MIC3 or MIC4) is not pinned down.

## Wiring

Generated by `scripts/catalog.py` from the `wiring` of [device.toml](device.toml);
`m5emu --wiring <device>` prints it as JSON.

| GPIO | wired to |
| --- | --- |
| 7 | I2C `i2c` SDA |
| 8 | I2C `i2c` SCL |
| 9 | I2S `i2s` DOUT; codec (es8311) data in from the SoC |
| 10 | I2S `i2s` WS |
| 11 | I2S `i2s` DIN; adc (es7210) data out to the SoC |
| 12 | I2S `i2s` BCLK |
| 13 | I2S `i2s` MCLK |
| 26 | lcd (st7703) backlight (esp32-p4-wifi6-touch-lcd-4b); lcd (jd9365) backlight (esp32-p4-wifi6-touch-lcd-3.4c, esp32-p4-wifi6-touch-lcd-4c, esp32-p4-wifi6-touch-lcd-8, esp32-p4-wifi6-touch-lcd-10.1); lcd (ili9881c) backlight (esp32-p4-wifi6-touch-lcd-7); lcd (st7701s) backlight (esp32-p4-wifi6-touch-lcd-4.3); lcd (hx8394) backlight (esp32-p4-wifi6-touch-lcd-5) |
| 27 | lcd (st7703) reset (esp32-p4-wifi6-touch-lcd-4b); lcd (jd9365) reset (esp32-p4-wifi6-touch-lcd-3.4c, esp32-p4-wifi6-touch-lcd-4c, esp32-p4-wifi6-touch-lcd-8, esp32-p4-wifi6-touch-lcd-10.1); lcd (ili9881c) reset (esp32-p4-wifi6-touch-lcd-7); lcd (st7701s) reset (esp32-p4-wifi6-touch-lcd-4.3); lcd (hx8394) reset (esp32-p4-wifi6-touch-lcd-5) |
| 32 | lcd (ek79007) backlight (esp32-p4-wifi6-touch-lcd-7b) |
| 33 | lcd (ek79007) reset (esp32-p4-wifi6-touch-lcd-7b) |
| 35 | key `boot` |
| 39 | SDMMC `sd` DAT0 |
| 40 | SDMMC `sd` DAT1 |
| 41 | SDMMC `sd` DAT2 |
| 42 | SDMMC `sd` DAT3 |
| 43 | SDMMC `sd` CLK |
| 44 | SDMMC `sd` CMD |
| 53 | amp (ns4150b) enable |
| 54 | co-processor (esp32c6) enable |

Pins with more than one use, by the class of `scripts/pinshare.py` that explains each (its `CLASSES` say why):

| GPIO | class | uses |
| --- | --- | --- |
| 10 | i2s-duplex | i2s.WS of `i2s` |
| 12 | i2s-duplex | i2s.bclk of `i2s` |
| 13 | shared-mclk | i2s.mclk of `i2s` |
| 35 | strap-key | key boot; strap |

| Part | Chip | Bus | Address, select | Lines |
| --- | --- | --- | --- | --- |
| lcd (esp32-p4-wifi6-touch-lcd-4b) | st7703 | dsi |  | reset gpio27, active low; backlight gpio26, active low |
| lcd (esp32-p4-wifi6-touch-lcd-3.4c, esp32-p4-wifi6-touch-lcd-4c) | jd9365 | dsi |  | reset gpio27, active low; backlight gpio26, active low |
| lcd (esp32-p4-wifi6-touch-lcd-7) | ili9881c | dsi |  | reset gpio27, active low; backlight GPIO26 |
| lcd (esp32-p4-wifi6-touch-lcd-8, esp32-p4-wifi6-touch-lcd-10.1) | jd9365 | dsi |  | reset gpio27, active low; backlight GPIO26 |
| lcd (esp32-p4-wifi6-touch-lcd-4.3) | st7701s | dsi |  | reset gpio27, active low; backlight gpio26, active low |
| lcd (esp32-p4-wifi6-touch-lcd-5) | hx8394 | dsi |  | reset gpio27; backlight GPIO26 |
| lcd (esp32-p4-wifi6-touch-lcd-7b) | ek79007 | dsi |  | reset gpio33, active low; backlight gpio32, active low |
| touch | gt911 | i2c | 0x5d / 0x14 |  |
| codec | es8311 | i2c | 0x18 |  |
| adc | es7210 | i2c | 0x40 | echo reference: inputs 3 hear codec |
| amp | ns4150b |  | after codec | enable GPIO53 |
| sd | sdcard | sd |  |  |

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 16 proofs on 9 of 9 devices ([firmware.toml](firmware.toml)), 16 with console checks, 15 with a golden (recorded here); they reached 10 of 10 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: no unit tests.
