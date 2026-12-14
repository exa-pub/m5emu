# XPT2046

XPTEK resistive touch controller, SPI.

## For the model

- ADS7846-compatible: a control byte (start bit 7, channel in bits 6-4, see [linux](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/input/touchscreen/ads7846.c#L167)) followed by a 12-bit result left-aligned in the next 16 clocks.
- LovyanGFX sends 0x91 (Y), 0xB1 (Z1), 0xD1 (X), 0xC1 (Z2) and ends with 0x80 to power down; it skips reading while PENIRQ is high ([LovyanGFX](https://github.com/lovyan03/LovyanGFX/blob/6b09d5c3bec906ad1b4b736ef5bb0060f097cdf9/src/lgfx/v1/touch/Touch_XPT2046.inl#L68)).
- m5emu: not modelled.

## Datasheets

- [Datasheet (BuyDisplay copy)](https://www.buydisplay.com/download/ic/XPT2046.pdf)
- No official datasheet from the maker linked yet (the copies above are mirrors).

## Reference drivers

- [LovyanGFX: Touch_XPT2046.inl](https://github.com/lovyan03/LovyanGFX/blob/6b09d5c3bec906ad1b4b736ef5bb0060f097cdf9/src/lgfx/v1/touch/Touch_XPT2046.inl)
- [linux: ads7846.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/input/touchscreen/ads7846.c)
- [atanisoft/esp_lcd_touch_xpt2046](https://github.com/atanisoft/esp_lcd_touch_xpt2046) (not checked)

## Devices using it (2 families, 2 variants)

[xiaozhi_vietnam/dtd](../../../../../devices/xiaozhi_vietnam/src/dtd), [xiaozhi_vietnam/nvt](../../../../../devices/xiaozhi_vietnam/src/nvt)
