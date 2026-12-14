# SSD1681

Solomon Systech e-paper controller, SPI.

## For the model

- SSD16xx command set: SWRESET 0x12, RAM windows 0x44/0x45, RAM counters 0x4E/0x4F, black RAM 0x24, red RAM 0x26, update control 0x22 then master activation 0x20; BUSY is high while the panel works ([esp-bsp commands](https://github.com/espressif/esp-bsp/blob/850ee485e9b03c32bc2a2bbc433dbfe98c132a6d/components/lcd/esp_lcd_ssd1681/esp_lcd_ssd1681_commands.h#L14), [BUSY wait](https://github.com/espressif/esp-bsp/blob/850ee485e9b03c32bc2a2bbc433dbfe98c132a6d/components/lcd/esp_lcd_ssd1681/esp_lcd_panel_ssd1681.c#L193)).
- 200x200 ([esp-bsp](https://github.com/espressif/esp-bsp/blob/850ee485e9b03c32bc2a2bbc433dbfe98c132a6d/components/lcd/esp_lcd_ssd1681/esp_lcd_panel_ssd1681.c#L27)).
- m5emu: not modelled.

## Datasheets

- [1.54inch_e-paper_V2_Datasheet.pdf](https://files.waveshare.com/wiki/common/1.54inch_e-paper_V2_Datasheet.pdf) (files.waveshare.com copy, from the research)
- [SSD1681 specification (Adafruit copy, linked by esp-bsp)](https://cdn-learn.adafruit.com/assets/assets/000/099/573/original/SSD1681.pdf)
- No official datasheet from the maker linked yet (the copies above are mirrors).

## Reference drivers

- [esp-bsp: esp_lcd_ssd1681](https://github.com/espressif/esp-bsp/tree/850ee485e9b03c32bc2a2bbc433dbfe98c132a6d/components/lcd/esp_lcd_ssd1681)
- [ZinggJM/GxEPD2](https://github.com/ZinggJM/GxEPD2) (not checked)

## Devices using it (2 families, 3 variants)

[waveshare/esp32_s3_epaper_1_54](../../../../../devices/waveshare/src/esp32_s3_epaper_1_54), [waveshare/esp32_c6_epaper_1_54](../../../../../devices/waveshare/src/esp32_c6_epaper_1_54)
