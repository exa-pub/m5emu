# RM67162

Raydium AMOLED display driver, 240 × 536, MIPI DCS over quad SPI (or SPI with D/C).

- m5emu: [mod.rs](mod.rs), a DCS panel spec on quad SPI with WRDISBV luminance.
- Reference driver: [T-Display-S3-AMOLED factory `rm67162.cpp`](https://github.com/Xinyuan-LilyGO/T-Display-S3-AMOLED/blob/master/examples/factory/rm67162.cpp),
  [LilyGo-AMOLED-Series `initSequence.cpp`](https://github.com/Xinyuan-LilyGO/LilyGo-AMOLED-Series/blob/master/src/initSequence.cpp)
- No public datasheet found.
- Devices: [lilygo/t_display_s3_amoled](../../../../../devices/lilygo/src/t_display_s3_amoled)

## Known discrepancies

Guesses: WRDISBV resets to 00h; RDDID reads 00h.
