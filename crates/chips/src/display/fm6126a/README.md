# FM6126A

HUB75 LED matrix shift driver.

## For the model

- Shift driver on the HUB75 data lines: the ESP32 clocks RGB data out in parallel (I2S/LCD DMA) and latches it per row.
- Needs a config write at start-up: two 16-bit registers (REG1 brightness, REG2 output enable) are shifted in with LAT held high for the last 11 and 12 clocks of a row ([ESP32-HUB75-MatrixPanel-DMA](https://github.com/mrcodetastic/ESP32-HUB75-MatrixPanel-DMA/blob/b0249c8764edee5e6bfe61761ca16f886bd8364a/src/ESP32-HUB75-MatrixPanel-leddrivers.cpp#L64)).
- xiaozhi's RGB-matrix board selects the FM6126A shift driver for 64x64 panels ([config.h](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/boards/waveshare/esp32-s3-rgb-matrix/config.h#L32)).
- m5emu: not modelled.

## Datasheets

- No official datasheet from the maker linked yet.

## Reference drivers

- [ESP32-HUB75-MatrixPanel-DMA: leddrivers.cpp](https://github.com/mrcodetastic/ESP32-HUB75-MatrixPanel-DMA/blob/b0249c8764edee5e6bfe61761ca16f886bd8364a/src/ESP32-HUB75-MatrixPanel-leddrivers.cpp)

## Devices using it (1 families, 1 variants)

[waveshare/esp32_s3_rgb_matrix](../../../../../devices/waveshare/src/esp32_s3_rgb_matrix)
