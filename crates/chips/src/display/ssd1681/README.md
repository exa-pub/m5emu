# SSD1681

Solomon Systech display controller, SPI.

## For the model

- E-paper controller over SPI with a BUSY pin; firmware writes a frame to RAM, then triggers a refresh and waits on BUSY (200x200).
- Datasheet link is the Waveshare 1.54" V2 panel sheet (SSD1681 command set).
- m5emu: not modelled.

## Datasheets

- [1.54inch_e-paper_V2_Datasheet.pdf](https://files.waveshare.com/wiki/common/1.54inch_e-paper_V2_Datasheet.pdf) (files.waveshare.com copy, from the research)
- No official datasheet from the maker linked yet (the copies above are mirrors).

## Reference drivers

- [esp-bsp: lcd/esp_lcd_ssd1681](https://github.com/espressif/esp-bsp/tree/master/components/lcd/esp_lcd_ssd1681)
- [ZinggJM/GxEPD2](https://github.com/ZinggJM/GxEPD2)

## Devices using it (2 families, 3 variants)

[waveshare/esp32_s3_epaper_1_54](../../../../../devices/waveshare/src/esp32_s3_epaper_1_54), [waveshare/esp32_c6_epaper_1_54](../../../../../devices/waveshare/src/esp32_c6_epaper_1_54)
