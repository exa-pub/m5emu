# Alientek ATK-DNESP32S3-BOX0 (正点原子)

ESP32-S3 board with a 1.54" 240x240 IPS LCD (ST7789, SPI) display; audio: ES8311.

Research records: `alientek-atk-dnesp32s3-box0` (fit good). Not emulated yet.

## Summary

- SoC: ESP32-S3, 2 cores at 240 MHz; 16 MB flash, PSRAM unknown. Empty sdkconfig_append: xiaozhi defaults (16 MB flash, octal PSRAM). PSRAM size and module not confirmed by vendor.
- Display: 1.54" 240x240 IPS LCD (ST7789, SPI)
- Audio: ES8311; mics: 1 x unnamed; duplex full, echo reference codec-internal

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/chips/src/soc/esp32_s3) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| display | [ST7789](../../../../crates/chips/src/display/st7789) | SPI |

## Links

- product: https://www.openedv.com/docs/boards/esp32/ATK-DNESP32S3B0.html
- product: https://www.cnblogs.com/zdyz/p/18844882
- wiki: https://www.openedv.com/thread-351780-1-1.html
- firmware: [xiaozhi-esp32 board config alientek/atk-dnesp32s3-box0](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/alientek/atk-dnesp32s3-box0)
- firmware: [Alientek BOX0 materials, Baidu pan A盘](https://pan.baidu.com/s/1fzAOlx1IwVFrRqcjtXqn2g)
- sources: [cnblogs.com](https://www.cnblogs.com/zdyz/p/19195670), [smzdm.com](https://www.smzdm.com/p/179214786/)
- runnable images: [firmware.toml](firmware.toml)

## Looks

- inputs: buttons: 3 keys: L (GPIO3), M (GPIO4, power/talk), R (GPIO0/BOOT)
- battery: 500 mAh Li-ion (vendor), ~2 h use claimed

## Confidence

medium - Vendor posts confirm 1.54-inch IPS, ESP32-S3, one mic, thin speaker, 500 mAh battery, 43 mm size; codec/display/pins from xiaozhi code. Module, PSRAM size, amp, mic part and charger unverified (schematic only in Baidu pan).
