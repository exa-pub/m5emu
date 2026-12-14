# ST7305

Sitronix reflective LCD (RLCD) controller, SPI.

## For the model

- The Waveshare RLCD 4.2 board drives a 400x300 panel ([config.h](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/boards/waveshare/esp32-s3-rlcd-4.2/config.h#L36)) with a vendor init starting NVM load 0xD6 and booster 0xD1, then CASET/RASET ([init](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/boards/waveshare/esp32-s3-rlcd-4.2/custom_lcd_display.cc#L197)); 1 bit per pixel, each byte a 4-wide by 2-tall block, bit `7 - (2*(x%4) + y%2)` ([LUT](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/boards/waveshare/esp32-s3-rlcd-4.2/custom_lcd_display.cc#L127)). The code does not name the chip, so ST7305 is unverified there.
- m5emu: not modelled.

## Datasheets

- No official datasheet from the maker linked yet.

## Reference drivers

- [xiaozhi: esp32-s3-rlcd-4.2/custom_lcd_display.cc](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/boards/waveshare/esp32-s3-rlcd-4.2/custom_lcd_display.cc)

## Devices using it (1 families, 1 variants)

[waveshare/esp32_s3_rlcd_4_2](../../../../../devices/waveshare/src/esp32_s3_rlcd_4_2)
