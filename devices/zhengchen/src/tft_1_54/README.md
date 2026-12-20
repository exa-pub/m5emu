# Zhengchen 1.54" TFT (征辰科技)

ESP32-S3 xiaozhi board with a 1.54" 240x240 TFT LCD (ST7789, SPI), in a Wi-Fi and a 4G build that
share pins (the 4G build adds an ML307 on 11/12).

Emulated as `--device zhengchen-1.54tft` ([mod.rs](mod.rs), [device.toml](device.toml)): the
ST7789, the I2S microphone and amplifier, BOOT and volume keys, the battery pad and charge status,
and the 4G build's ML307. Pins from config.h, the same in v2.2.6 and v2.6.0. Firmware:
[firmware.toml](firmware.toml) (v2.6.0 has a firmware bug, described there).

## Summary

- SoC: ESP32-S3, 2 cores at 240 MHz; flash size unknown, PSRAM unknown. config.json has an empty
  sdkconfig_append (xiaozhi defaults: 16 MB flash, octal PSRAM); sizes not confirmed by the
  vendor.
- Display: 1.54" 240x240 TFT LCD (ST7789, SPI)
- Audio: unnamed; mics: 1 x I2S; duplex full, echo reference software-only

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| mic | [I2S mic (part not named)](../../../../crates/chips/src/audio/i2s_mic) | I2S |
| display | [ST7789](../../../../crates/chips/src/display/st7789) | SPI |
| modem | [ML307](../../../../crates/chips/src/radio/ml307) | UART (AT) |
| amp | [I2S amp (part not named)](../../../../crates/chips/src/audio/i2s_amp) | I2S |

## Links

- product: https://e.tb.cn/h.6Gl2LC7rsrswQZp ([item](https://item.taobao.com/item.htm?id=910415649347),
  needs a login)
- xiaozhi boards: [1.54tft-ml307](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/zhengchen/1.54tft-ml307), [1.54tft-wifi](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/zhengchen/1.54tft-wifi)

## Looks

- inputs: BOOT (GPIO 0); volume+ (GPIO 10); volume- (GPIO 39)
- battery: LiPo; ADC1_CH7 (GPIO 8)

## Known discrepancies

- The battery divider is taken to halve the cell (it fits the ADC levels of `power_manager.h`),
  the board to be on USB and charging (GPIO 9 high).
- The GPIO 2 latch is not modelled.
- The looks are a guess (nothing published without a login).
- Known from the board code only: the mic and amp parts, the module, the PSRAM and flash sizes,
  the charger and the battery are unverified.

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 2 proofs on 1 of 1 device ([firmware.toml](firmware.toml)), 2 with console checks, 2 with a golden (recorded here); they reached 3 of 4 modelled parts, not i2s_mic ([coverage](../../../../docs/coverage.json)).
- E3: 2 unit tests.
- E1: 2 guesses marked in the code.
