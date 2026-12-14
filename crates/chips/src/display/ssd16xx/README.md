# SSD16xx (exact IC unverified)

Solomon Systech e-paper controller, SPI (exact part unverified).

## For the model

- The maza-ai boards drive a 128x296 panel ([config.h](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/boards/maza-ai/esp32-s3/config.h#L41)) with xiaozhi's shared EPD driver: SSD16xx window/RAM commands plus dummy-line 0x3A, gate time 0x3B and soft start 0x0C, which suggests an older SSD1608/IL3820-class part ([epd_display.cc](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/display/epd_display/epd_display.cc#L257)). The exact IC stays unverified.
- m5emu: not modelled.

## Datasheets

- No official datasheet from the maker linked yet.

## Reference drivers

- [xiaozhi: display/epd_display/epd_display.cc](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/display/epd_display/epd_display.cc)
- [ZinggJM/GxEPD2](https://github.com/ZinggJM/GxEPD2) (not checked)

## Devices using it (2 families, 2 variants)

[maza_ai/esp32_s3](../../../../../devices/maza_ai/src/esp32_s3), [maza_ai/esp32_s31](../../../../../devices/maza_ai/src/esp32_s31)
