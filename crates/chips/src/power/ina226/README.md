# INA226

Texas Instruments current / voltage monitor, I2C. Address 0x40-0x4F from A0/A1 (range unverified); M5Unified uses 0x40 and 0x41 ([M5Unified Power_Class.hpp](https://github.com/m5stack/M5Unified/blob/fb20bf98cf73416bf15e004cd4b2237972900f7d/src/utility/Power_Class.hpp#L547)).

Modelled in m5emu: [mod.rs](mod.rs); the board says what is measured.

## For the model

- 16-bit big-endian registers; die ID reg 0xFF reads 0x2260 ([M5Unified INA226_Class.inl](https://github.com/m5stack/M5Unified/blob/fb20bf98cf73416bf15e004cd4b2237972900f7d/src/utility/power/INA226_Class.inl#L23)). Manufacturer ID at 0xFE (0x5449 "TI" in the INA2xx family, [ESPHome ina2xx_base](https://github.com/esphome/esphome/blob/e7756d910d1228a6e7b5d4227cc49322ab385fee/esphome/components/ina2xx_base/ina2xx_base.cpp#L239)).

## Known discrepancies

- Configuration resets to 0x4127 (guess); conversions are always complete (CVRF set), averaging and conversion time do not delay them; the alert output is not modelled.

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: 9 firmware proofs reached it (8 with console checks, 9 with a golden picture) on 4 devices, of 12 on devices that carry it ([coverage](../../../../../docs/coverage.json)): transfers of each proof's run that reached the model, recorded by `scripts/regress.py --coverage`.
- E3: 1 unit test in this directory; whether their expected values come from the datasheet or from the model is not reviewed yet.
- E3 (robustness): `tests/fuzz.rs` sends it any I2C transaction without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 1 entry under [Known discrepancies](#known-discrepancies).

## Datasheets

- [Datasheet (TI)](https://www.ti.com/lit/ds/symlink/ina226.pdf)

## Reference drivers

- [linux ina2xx.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/hwmon/ina2xx.c)
- [M5Unified INA226_Class.inl](https://github.com/m5stack/M5Unified/blob/fb20bf98cf73416bf15e004cd4b2237972900f7d/src/utility/power/INA226_Class.inl)
- [ESPHome ina226.cpp](https://github.com/esphome/esphome/blob/e7756d910d1228a6e7b5d4227cc49322ab385fee/esphome/components/ina226/ina226.cpp)

## Devices using it (2 families, 2 variants)

[m5stack/stackchan](../../../../../devices/m5stack/src/stackchan), [m5stack/tab5](../../../../../devices/m5stack/src/tab5)
