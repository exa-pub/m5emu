# XL9535

XINLUDA IO expander, I2C, I2C address 0x20-0x27.

## For the model

- 16-bit GPIO expander; LilyGO drives it with the same driver as XL9555 (Xl95x5), so the TCA9535/9555 register map applies (see [XL9555](../xl9555/README.md)). m5emu: not modelled.
- T-Display-P4 uses address 0x20 ([xiaozhi t_display_p4_config.h](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/boards/lilygo/t-display-p4/t_display_p4_config.h#L160), [lilygo-t-display-p4.cc](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/boards/lilygo/t-display-p4/lilygo-t-display-p4.cc#L62-L63)). The full 0x20-0x27 range is (unverified).

## Datasheets

- No official datasheet from the maker linked yet.

## Reference drivers

- [esp-bsp: esp_io_expander_tca95xx_16bit](https://github.com/espressif/esp-bsp/blob/850ee485e9b03c32bc2a2bbc433dbfe98c132a6d/components/io_expander/esp_io_expander_tca95xx_16bit/esp_io_expander_tca95xx_16bit.c)
- [xiaozhi: lilygo/t-display-p4](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/boards/lilygo/t-display-p4/lilygo-t-display-p4.cc)

## Devices using it (2 families, 2 variants)

[dfrobot/unihiker_k10](../../../../../devices/dfrobot/src/unihiker_k10), [lilygo/t_display_p4](../../../../../devices/lilygo/src/t_display_p4)
