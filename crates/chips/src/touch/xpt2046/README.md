# XPT2046

XPTEK touch controller, SPI.

## For the model

- Resistive touch ADC on SPI (ADS7846-compatible): one command byte, 12-bit result.
- m5emu: not modelled.

## Datasheets

- [Datasheet (BuyDisplay copy)](https://www.buydisplay.com/download/ic/XPT2046.pdf)
- No official datasheet from the maker linked yet (the copies above are mirrors).

## Reference drivers

- [linux: touchscreen/ads7846.c](https://github.com/torvalds/linux/blob/master/drivers/input/touchscreen/ads7846.c)
- [LovyanGFX: touch/Touch_XPT2046.hpp](https://github.com/lovyan03/LovyanGFX/blob/master/src/lgfx/v1/touch/Touch_XPT2046.hpp)
- [atanisoft/esp_lcd_touch_xpt2046](https://github.com/atanisoft/esp_lcd_touch_xpt2046)

## Devices using it (2 families, 2 variants)

[xiaozhi_vietnam/dtd](../../../../../devices/xiaozhi_vietnam/src/dtd), [xiaozhi_vietnam/nvt](../../../../../devices/xiaozhi_vietnam/src/nvt)
