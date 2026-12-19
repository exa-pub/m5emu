# INA3221

Texas Instruments three-channel current / voltage monitor, I2C. Default address 0x40 ([M5Unified INA3221_Class.hpp](https://github.com/m5stack/M5Unified/blob/fb20bf98cf73416bf15e004cd4b2237972900f7d/src/utility/power/INA3221_Class.hpp#L22)); 0x40-0x43 from the A0 strap (unverified).

## For the model

- Die ID reg 0xFF reads 0x3220 ([M5Unified INA3221_Class.inl](https://github.com/m5stack/M5Unified/blob/fb20bf98cf73416bf15e004cd4b2237972900f7d/src/utility/power/INA3221_Class.inl#L23)).
- Core2 v1.1 pairs it with the AXP2101 ([M5Unified Power_Class.inl](https://github.com/m5stack/M5Unified/blob/fb20bf98cf73416bf15e004cd4b2237972900f7d/src/utility/Power_Class.inl#L1336)). Modelled in m5emu.

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: 1 firmware proof reached it (0 with console checks, 1 with a golden picture) on 1 device, of 1 on devices that carry it ([coverage](../../../../../docs/coverage.json)): transfers of each proof's run that reached the model, recorded by `scripts/regress.py --coverage`.
- E3: 1 unit test in this directory; whether their expected values come from the datasheet or from the model is not reviewed yet.
- E3 (robustness): `tests/fuzz.rs` sends it any I2C transaction without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.

## Datasheets

- [Datasheet (TI)](https://www.ti.com/lit/ds/symlink/ina3221.pdf)

## Reference drivers

- [linux ina3221.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/hwmon/ina3221.c)
- [M5Unified INA3221_Class.inl](https://github.com/m5stack/M5Unified/blob/fb20bf98cf73416bf15e004cd4b2237972900f7d/src/utility/power/INA3221_Class.inl)
- [ESPHome ina3221.cpp](https://github.com/esphome/esphome/blob/e7756d910d1228a6e7b5d4227cc49322ab385fee/esphome/components/ina3221/ina3221.cpp)

## Devices using it (1 families, 1 variants)

[m5stack/core2](../../../../../devices/m5stack/src/core2) (option)
