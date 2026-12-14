# ST7789

Sitronix display controller, SPI, 8080, SPI (LCD) / I2C (OLED).

## For the model

- SPI (or 8080) TFT controller, 240x320 frame memory; smaller panels sit at an offset in it. MIPI DCS command set: CASET 0x2A, RASET 0x2B, RAMWR 0x2C, MADCTL 0x36, COLMOD 0x3A; RDDID 0x04. m5emu: a PanelSpec in the panel model (ST7789V2 135x240).

## Datasheets

- [ST7789V datasheet v1.3, copy hosted by Espressif](https://dl.espressif.com/dl/schematics/LCD_ST7789.pdf)
- [ST7789V3 datasheet (Waveshare copy)](https://files.waveshare.com/wiki/common/ST7789V3_V0.1.pdf)
- No official datasheet from the maker linked yet (the copies above are mirrors).

## Reference drivers

- [esp-idf: src/esp_lcd_panel_st7789.c](https://github.com/espressif/esp-idf/blob/master/components/esp_lcd/src/esp_lcd_panel_st7789.c)
- [Arduino_GFX: display/Arduino_ST7789.cpp](https://github.com/moononournation/Arduino_GFX/blob/master/src/display/Arduino_ST7789.cpp)
- [LovyanGFX: panel/Panel_ST7789.hpp](https://github.com/lovyan03/LovyanGFX/blob/master/src/lgfx/v1/panel/Panel_ST7789.hpp)
- [linux: panel/panel-sitronix-st7789v.c](https://github.com/torvalds/linux/blob/master/drivers/gpu/drm/panel/panel-sitronix-st7789v.c)
- [linux: fbtft/fb_st7789v.c](https://github.com/torvalds/linux/blob/master/drivers/staging/fbtft/fb_st7789v.c)

## Devices using it (54 families, 57 variants)

[espressif/esp32_s3_box_lite](../../../../../devices/espressif/src/esp32_s3_box_lite), [espressif/sparkbot](../../../../../devices/espressif/src/sparkbot), [m5stack/sticks3](../../../../../devices/m5stack/src/sticks3), [espressif/esp32_s3_eye](../../../../../devices/espressif/src/esp32_s3_eye), [espressif/esp_sensairshuttle](../../../../../devices/espressif/src/esp_sensairshuttle), [m5stack/cardputer](../../../../../devices/m5stack/src/cardputer), [alientek/atk_dnesp32s3](../../../../../devices/alientek/src/atk_dnesp32s3), [alientek/atk_dnesp32s3_box](../../../../../devices/alientek/src/atk_dnesp32s3_box), [alientek/atk_dnesp32s3_box0](../../../../../devices/alientek/src/atk_dnesp32s3_box0), [alientek/atk_dnesp32s3_box2](../../../../../devices/alientek/src/atk_dnesp32s3_box2), [alientek/atk_dnesp32s3_box3](../../../../../devices/alientek/src/atk_dnesp32s3_box3), [alientek/atk_dnesp32s3m](../../../../../devices/alientek/src/atk_dnesp32s3m), [chd/esp32_s3_box](../../../../../devices/chd/src/esp32_s3_box), [chd/esp32_s3_eye](../../../../../devices/chd/src/esp32_s3_eye), [diy/bread_compact_esp32_s3](../../../../../devices/diy/src/bread_compact_esp32_s3), [freenove/media_kit_1_14](../../../../../devices/freenove/src/media_kit_1_14), [generic/aicoders3](../../../../../devices/generic/src/aicoders3), [generic/lc_s3_wifi_1_54_tft](../../../../../devices/generic/src/lc_s3_wifi_1_54_tft), [genjutech/s3_1_54_tft](../../../../../devices/genjutech/src/s3_1_54_tft), [kevin/sp_dev](../../../../../devices/kevin/src/sp_dev), [lceda/eda_tv_pro](../../../../../devices/lceda/src/eda_tv_pro), [lckfb/szpi_esp32_s3](../../../../../devices/lckfb/src/szpi_esp32_s3), [lilygo/t_cameraplus_s3](../../../../../devices/lilygo/src/t_cameraplus_s3), [minsi/k08_dual](../../../../../devices/minsi/src/k08_dual), and 30 more: see [docs/devices.md](../../../../../docs/devices.md).
