# CST820

Hynitron touch controller, I2C. Modelled by the [CST816 model](../cst816/mod.rs) with
`Variant::Cst820` ([mod.rs](mod.rs)); its known discrepancies are in the [CST816
README](../cst816/README.md#known-discrepancies).

## For the model

- Same register map as the CST816: SensorLib's CST816 driver accepts chip ID 0xB7 for the CST820 at
  0xA7 ([SensorLib](https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/touch/TouchDrvCST816.hpp#L114)), so one model can serve both. I2C 0x15.
- xiaozhi drives the CST820B with the esp-bsp CST816S driver and resets it before probing because a
  sleeping CST820B may not acknowledge its address ([amoled_2_06_touch.h](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/boards/waveshare/amoled_2_06_touch.h#L18)).
- m5emu: modelled as a CST816 variant.

## Correctness

[Evidence](../../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (other bullets are kept):

- E4: 9 proofs reached it (7 with console checks, 9 with a golden picture) on 6 devices, of 15 on devices that carry it ([coverage](../../../../../docs/coverage.json)).
- E3: 7 unit tests of the shared model ([cst816](../cst816)); none for this variant.
- E3 (robustness): `tests/fuzz.rs` sends the shared model ([cst816](../cst816)) any I2C transaction without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E5 ([driver oracle](../../../../../tests/driver-oracle/README.md), nightly): LovyanGFX and
  esp_lcd_touch find fingers in the corners.

## Datasheets

- [CST820B_datasheet.pdf](https://m5stack-doc.oss-cn-shenzhen.aliyuncs.com/1242/CST820B_datasheet.pdf) (m5stack-doc.oss-cn-shenzhen.aliyuncs.com copy)

## Reference drivers

- [SensorLib: TouchDrvCST816.cpp](https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/touch/TouchDrvCST816.cpp)
- [esp-bsp: esp_lcd_touch_cst816s](https://github.com/espressif/esp-bsp/tree/850ee485e9b03c32bc2a2bbc433dbfe98c132a6d/components/lcd_touch/esp_lcd_touch_cst816s)
