# NV3030B

Novatek display controller, SPI.

## For the model

- Only driver found is board code in xiaozhi ([esp_lcd_nv3030b.c](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/boards/wk-esp32s3-dev/esp_lcd_nv3030b.c)); resolution not confirmed (unverified).
- m5emu: `dcs::Panel` with a 240 × 320 RAM (`mod.rs`); the vendor registers are accepted and ignored.

## Datasheets

- No official datasheet from the maker linked yet.

## Reference drivers

- [xiaozhi: wk-esp32s3-dev/esp_lcd_nv3030b.c](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/boards/wk-esp32s3-dev/esp_lcd_nv3030b.c)

## Devices using it (3 families, 3 variants)

[assistant_core/box_1_83_2mic](../../../../../devices/assistant_core/src/box_1_83_2mic), [assistant_core/box_2_0_touch](../../../../../devices/assistant_core/src/box_2_0_touch), [wk/esp32_s3_dev](../../../../../devices/wk/src/esp32_s3_dev) (option)
