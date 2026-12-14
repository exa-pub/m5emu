# SSD1677

Solomon Systech display controller, SPI.

## For the model

- E-paper controller over SPI with a BUSY pin; firmware writes a frame to RAM, then triggers a refresh and waits on BUSY (up to 800x480).
- m5emu: not modelled.

## Datasheets

- No official datasheet from the maker linked yet.

## Reference drivers

- [M5GFX: panel/Panel_SSD1677.hpp](https://github.com/m5stack/M5GFX/blob/master/src/lgfx/v1/panel/Panel_SSD1677.hpp)
- [ZinggJM/GxEPD2](https://github.com/ZinggJM/GxEPD2)

## Devices using it (2 families, 2 variants)

[waveshare/esp32_s3_epaper_3_97](../../../../../devices/waveshare/src/esp32_s3_epaper_3_97), [seeed/reterminal_sticky](../../../../../devices/seeed/src/reterminal_sticky)
