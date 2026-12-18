# ST7262

Sitronix RGB panel driver.

## For the model

- No command interface used by the boards' firmware: the ESP32-S3 streams pixels from PSRAM through the generic RGB panel driver ([esp-idf](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/esp_lcd/rgb/esp_lcd_panel_rgb.c)). (Absence of a register interface unverified.)
- m5emu: modelled in [mod.rs](mod.rs): no commands, the RGB stream shown from power-on.

## Datasheets

- [ST7262E43_V0.1_201905.pdf](https://dl.espressif.com/dl/schematics/ST7262E43_V0.1_201905.pdf) (dl.espressif.com copy, from the research)
- [ST7262.pdf](https://files.waveshare.com/wiki/common/ST7262.pdf) (files.waveshare.com copy, from the research)
- No official datasheet from the maker linked yet (the copies above are mirrors).

## Reference drivers

- [esp-idf: esp_lcd_panel_rgb.c](https://github.com/espressif/esp-idf/blob/2ef4b3a9efb42740056f535aa2ff3312f8434c38/components/esp_lcd/rgb/esp_lcd_panel_rgb.c)

## Devices using it (4 families, 4 variants)

[espressif/esp32_s3_lcd_ev_board](../../../../../devices/espressif/src/esp32_s3_lcd_ev_board), [espressif/esp32_s31_korvo_1](../../../../../devices/espressif/src/esp32_s31_korvo_1), [waveshare/esp32_s3_touch_lcd_4_3c](../../../../../devices/waveshare/src/esp32_s3_touch_lcd_4_3c), [waveshare/esp32_s3_touch_lcd_7c](../../../../../devices/waveshare/src/esp32_s3_touch_lcd_7c)
