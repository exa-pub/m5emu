# Zectrix S3 ePaper 4.2

ESP32-S3 board with a 4.2" 400x300 e-paper (SSD2683, SPI) display; audio: ES8311.

Research records: `zectrix-s3-epaper-4.2` (fit ideal). Not emulated: its 4.2" 400 × 300 e-paper has an SSD2683, whose
datasheet is not public and whose only driver, xiaozhi's board code (`custom_lcd_display.cc`
L555-830), mixes UltraChip-style commands (00h, 04h, 12h, 10h with two bits a pixel packed by
`bitInterleave`, E0h/E6h/A5h) with SSD16xx-style partial windows (44h, 45h, 4Eh) and reads the
temperature back with 40h over the data line turned around (3-wire SPI): too much of the
controller would be guessed to call a model of it the board. Both images (xiaozhi v2.6.0 and
Zectrix's demo) need it. Its other pins are known (xiaozhi's config.h: I2C 47 / 48 with the
ES8311, a PCF8563 and the NFC tag at 0x55; I2S MCLK 14, WS 38, BCLK 15, DIN 16, DOUT 45, PA 46,
audio supply 42; the e-paper on SCK 12, MOSI 13, CS 11, D/C 10, reset 9, BUSY 8 (low = busy),
supply 6; the latch 17; keys 0, 39, 18).

## Summary

- SoC: ESP32-S3, 2 cores at 240 MHz; 16 MB flash, 8 MB octal (firmware-implied) PSRAM
- Display: 4.2" 400x300 e-paper (SSD2683, SPI)
- Audio: ES8311; mics: ? x analog; duplex full, echo reference codec-internal

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| display | [SSD2683](../../../../crates/chips/src/display/ssd2683) | SPI |
| rtc | [PCF8563](../../../../crates/chips/src/rtc/pcf8563) | I2C |

Other parts: GT23SC6699 (NFC tag, I2C 0x55, power GPIO21, field-detect GPIO7)

## Links

- firmware images to test with: [firmware.toml](firmware.toml)
- product: https://wiki.zectrix.com/en/hardware/note/spec
- pinout: https://github.com/itopinion/zectrix-note4-epd-demo/blob/main/docs/HARDWARE.md
- firmware: [xiaozhi board](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/zectrix/zectrix-s3-epaper-4.2)
- firmware: [Zectrix EPD/hardware reference demo (ESP-IDF, MIT)](https://github.com/itopinion/zectrix-note4-epd-demo)
- firmware: [xiaozhi-zectrix (dual boot)](https://github.com/cattei/xiaozhi-zectrix/tree/zectrix)
- sources: [cnx-software.com](https://www.cnx-software.com/2026/08/05/zectrix-note-4-a-4-2-inch-esp32-s3-wireless-e-paper-display-for-voice-tasks/), [tindie.com](https://www.tindie.com/products/zectrix/zectrix-note-4/), [github.com](https://github.com/78/xiaozhi-esp32/pull/2154)

## Looks

- case: ABS, 97 x 97 x 8.75 mm including the magnetic back ([spec](https://wiki.zectrix.com/en/hardware/note/spec), [CNX review](https://www.cnx-software.com/2026/08/05/zectrix-note-4-a-4-2-inch-esp32-s3-wireless-e-paper-display-for-voice-tasks/))
- front: 4.2" 400x300 mono e-paper (Note 4C: four-colour BWRY) and the voice/confirm button; side: function and power buttons (count and exact positions not published)
- USB-C (charge/data), one status LED, speaker, mic, NFC; expansion pads 3.3V/GND/TX/RX/2x GPIO; battery 2000+ mAh; no mechanical drawing published
- inputs: OK/voice button GPIO0; UP GPIO39; DOWN/power GPIO18 (3 s hold = shutdown)
- battery: 2000+ mAh Li-ion (vendor spec); latch GPIO17; ADC voltage

## Confidence

medium - Product is the ZecTrix NOTE4 (97x97x8.75 mm). Memory, battery, display from the vendor wiki; controller SSD2683 and GPIO map from the vendor-licensed demo; RTC/NFC parts from code. Amp, mic, charger parts and module name not stated.
