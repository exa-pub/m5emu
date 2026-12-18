# CH32V006 (Waveshare expander firmware)

WCH IO expander, I2C.

## For the model

- WCH RISC-V MCU running Waveshare expander firmware. m5emu: the [CH32V003](../ch32v003/README.md) model, re-exported in [mod.rs](mod.rs).
- Conflict: xiaozhi drives both boards listed here with the CH32V003 driver at its address ([esp32_s3_touch_lcd_7c.cc](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/boards/waveshare/esp32-s3-touch-lcd-7c/esp32_s3_touch_lcd_7c.cc#L153)), and the ESP32-C5-Touch-LCD-3.5 README names a CH32V003 ([README.md](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/boards/waveshare/esp32-c5-touch-lcd-3.5/README.md#L15)). Treat it as the [CH32V003](../ch32v003/README.md) protocol. The ESP32-C5-Touch-LCD-3.5's schematic names a CH32V006K8U7.

## Datasheets

- [CH32V006 product page (WCH)](https://www.wch-ic.com/products/CH32V006.html)

## Reference drivers

- [Waveshare-ESP32-components: custom_io_expander_ch32v003](https://github.com/waveshareteam/Waveshare-ESP32-components/blob/c98841fb730c1b9e50f86391d149c872541d0919/sensor/custom_io_expander_ch32v003/custom_io_expander_ch32v003.c)

## Devices using it (2 families, 2 variants)

[waveshare/esp32_s3_touch_lcd_7c](../../../../../devices/waveshare/src/esp32_s3_touch_lcd_7c), [waveshare/esp32_c5_touch_lcd_3_5](../../../../../devices/waveshare/src/esp32_c5_touch_lcd_3_5)
