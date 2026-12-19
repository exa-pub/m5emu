# FM6126A

HUB75 LED matrix shift driver.

## For the model

- Shift driver on the HUB75 data lines: the ESP32 clocks RGB data out in parallel (I2S/LCD DMA) and latches it per row.
- Needs a config write at start-up: two 16-bit registers (REG1 brightness, REG2 output enable) are shifted in with LAT held high for the last 11 and 12 clocks of a row ([ESP32-HUB75-MatrixPanel-DMA](https://github.com/mrcodetastic/ESP32-HUB75-MatrixPanel-DMA/blob/b0249c8764edee5e6bfe61761ca16f886bd8364a/src/ESP32-HUB75-MatrixPanel-leddrivers.cpp#L64)).
- xiaozhi's RGB-matrix board selects the FM6126A shift driver for 64x64 panels ([config.h](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/boards/waveshare/esp32-s3-rgb-matrix/config.h#L32)).
- m5emu: modelled in [mod.rs](mod.rs) as a [HUB75 panel](../hub75.rs) with this driver: columns shifted on CLK, latched on LAT, the addressed rows lit while OE is low, the light of a refresh shown in sRGB; LAT held over 11 or 12 clocks writes REG1 or REG2 ([esp-hub75 fm6126a.cpp](https://github.com/esphome-libs/esp-hub75/blob/a087930a2d1d4b45f43dd8a0118a8804432ed11c/components/hub75/src/drivers/fm6126a.cpp)), kept but without effect on the picture (guess).

## Known discrepancies

- A HUB75 panel is shown as one refresh's light per LED against its row's time, in sRGB; the
  FM6126A's registers do not change it.

## Correctness

[Evidence](../../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (other bullets are kept):

- E4: 4 proofs reached it (3 with console checks, 4 with a golden picture) on 1 device, of 6 on devices that carry it ([coverage](../../../../../docs/coverage.json)).
- E3: 4 unit tests of the shared model ([hub75](../hub75.rs)); none for this variant.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 1 entry under [Known discrepancies](#known-discrepancies).

## Datasheets

- No official datasheet from the maker linked yet.

## Reference drivers

- [esp-hub75 v0.3.6: drivers/fm6126a.cpp, platforms/gdma/gdma_dma.cpp](https://github.com/esphome-libs/esp-hub75/tree/a087930a2d1d4b45f43dd8a0118a8804432ed11c/components/hub75/src)
- [Waveshare's FM6126A.md](https://github.com/waveshareteam/ESP32-S3-RGB-Matrix/blob/6e92fbe4f982d078150fa901fcc48e3f19b59313/example/arduino_v3.3.7/04_OtherShiftDriverPanel/FM6126A.md) (register bits by measurement)
- [ESP32-HUB75-MatrixPanel-DMA: leddrivers.cpp](https://github.com/mrcodetastic/ESP32-HUB75-MatrixPanel-DMA/blob/b0249c8764edee5e6bfe61761ca16f886bd8364a/src/ESP32-HUB75-MatrixPanel-leddrivers.cpp)

## Devices using it (1 families, 1 variants)

[waveshare/esp32_s3_rgb_matrix](../../../../../devices/waveshare/src/esp32_s3_rgb_matrix)
