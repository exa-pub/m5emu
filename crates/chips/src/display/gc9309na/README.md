# GC9309NA

GalaxyCore display controller, SPI.

## For the model

- Only driver found is board code in xiaozhi (`esp_lcd_new_panel_gc9309na`), on a 240x296 panel ([driver](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/boards/jiuchuan-s3/esp_lcd_panel_gc9301.c#L41), [config.h](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/boards/jiuchuan-s3/config.h#L40)). Uses the DCS sleep/window commands.
- m5emu: [mod.rs](mod.rs), a stub on the DCS panel model (RAM size from the driver's window, RDDID unknown).

## Datasheets

- No official datasheet from the maker linked yet.

## Reference drivers

- [xiaozhi: jiuchuan-s3/esp_lcd_panel_gc9301.c](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/boards/jiuchuan-s3/esp_lcd_panel_gc9301.c)

## Devices using it (1 families, 1 variants)

[jiuchuan/esp32_s3](../../../../../devices/jiuchuan/src/esp32_s3)
