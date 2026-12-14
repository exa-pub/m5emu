# XL9535

XINLUDA IO expander, I2C, I2C address 0x20-0x27.

## For the model

- 16-bit GPIO expander, eight registers: input 0/1, output 2/3, polarity 4/5, configuration 6/7 (TCA9535 clone).
- m5emu: not modelled.

## Datasheets

- No official datasheet from the maker linked yet.

## Reference drivers

- [esp-bsp: io_expander/esp_io_expander_tca95xx_16bit](https://github.com/espressif/esp-bsp/tree/master/components/io_expander/esp_io_expander_tca95xx_16bit)

## Devices using it (2 families, 2 variants)

[dfrobot/unihiker_k10](../../../../../devices/dfrobot/src/unihiker_k10), [lilygo/t_display_p4](../../../../../devices/lilygo/src/t_display_p4)
