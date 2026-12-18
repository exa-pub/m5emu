# JD9165

Jadard display controller, MIPI-DSI.

## For the model

- 1024x600 timing in esp-iot-solution ([header](https://github.com/espressif/esp-iot-solution/blob/11ba5269a35a5a37f1fdb9982352b26091bf7f94/components/display/lcd/esp_lcd_jd9165/include/esp_lcd_jd9165.h#L102)), driven as a DPI (video-mode) panel.
- m5emu: `dcs::Panel` in video mode with the 30h page select (`mod.rs`); the vendor registers are kept without effect.

## Datasheets

- [JD9165A datasheet (Espressif copy)](https://dl.espressif.com/AE/esp-iot-solution/JD9165A-A_DS_V0.0.1-0621.pdf)
- No official datasheet from the maker linked yet (the copies above are mirrors).

## Reference drivers

- [esp-iot-solution: esp_lcd_jd9165](https://github.com/espressif/esp-iot-solution/tree/11ba5269a35a5a37f1fdb9982352b26091bf7f94/components/display/lcd/esp_lcd_jd9165)

## Devices using it (1 families, 1 variants)

[guition/jc1060p470](../../../../../devices/guition/src/jc1060p470)
