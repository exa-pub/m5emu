# Alientek ATK-DNESP32S3-BOX0 (正点原子)

ESP32-S3 pocket AI box, 43 mm in size, with a 1.54" 240x240 IPS LCD (ST7789, SPI), an ES8311
codec, one mic, a thin speaker and a 500 mAh battery (per the vendor's posts).

Emulated as `--device atk-dnesp32s3-box0` ([device.toml](device.toml), [Wiring](#wiring)),
firmware in [firmware.toml](firmware.toml): the ST7789, the ES8311 (no MCLK) on its switched
supply, the L and R keys and the active-high middle key, the charger's status on GPIO 48. Codec,
display and pins from xiaozhi's code.

## Summary

- SoC: ESP32-S3, 2 cores at 240 MHz; 16 MB flash, PSRAM unknown. Empty sdkconfig_append: xiaozhi
  defaults (16 MB flash, octal PSRAM). PSRAM size and module not confirmed by vendor.
- Display: 1.54" 240x240 IPS LCD (ST7789, SPI)
- Audio: ES8311; mics: 1 x unnamed; duplex full, echo reference codec-internal

## Parts

| Function | Part | Bus |
| --- | --- | --- |
| soc | [ESP32-S3](../../../../crates/soc/esp32s3) |  |
| codec | [ES8311](../../../../crates/chips/src/audio/es8311) | I2C + I2S |
| display | [ST7789](../../../../crates/chips/src/display/st7789) | SPI |

## Links

- product: https://www.openedv.com/docs/boards/esp32/ATK-DNESP32S3B0.html
- product: https://www.cnblogs.com/zdyz/p/18844882
- wiki: https://www.openedv.com/thread-351780-1-1.html
- [xiaozhi board alientek/atk-dnesp32s3-box0](https://github.com/78/xiaozhi-esp32/tree/main/main/boards/alientek/atk-dnesp32s3-box0)
- [Alientek BOX0 materials (with the schematic), Baidu pan A盘](https://pan.baidu.com/s/1fzAOlx1IwVFrRqcjtXqn2g)
- [cnblogs.com](https://www.cnblogs.com/zdyz/p/19195670), [smzdm.com](https://www.smzdm.com/p/179214786/)

## Looks

- keys: L (GPIO 3), M (GPIO 4, power and talk), R (GPIO 0, BOOT)
- battery: 500 mAh Li-ion (vendor), about 2 h of use claimed

## Known discrepancies

- The board is taken to be on USB (GPIO 48 low), so releasing the power latch on GPIO 2 (the
  firmware does so when the middle key is released during Wi-Fi configuration) does not switch
  it off.
- The battery ADC and the charge control are not modelled; the amplifier is taken as always on.
- The looks are estimates.
- Unverified: the module, the PSRAM size, the amplifier, the mic and the charger.

## Wiring

## Correctness

[Evidence](../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (chips: their READMEs):

- E4: 1 proof on 1 of 1 device ([firmware.toml](firmware.toml)), 1 with console checks, 1 with a golden (recorded here); they reached 2 of 2 modelled parts ([coverage](../../../../docs/coverage.json)).
- E3: 2 unit tests.
- E1: 1 guess marked in the code.
