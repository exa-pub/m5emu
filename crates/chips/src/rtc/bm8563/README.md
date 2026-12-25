# BM8563

Belling RTC, I2C, I2C address 0x51 ([ESPHome bm8563](https://github.com/esphome/esphome/blob/e7756d910d1228a6e7b5d4227cc49322ab385fee/esphome/components/bm8563/time.py#L10)).

## For the model

- PCF8563 register layout: control 0x00-0x01, BCD time from 0x02, timer control 0x0E, timer 0x0F
  ([ESPHome bm8563.cpp](https://github.com/esphome/esphome/blob/e7756d910d1228a6e7b5d4227cc49322ab385fee/esphome/components/bm8563/bm8563.cpp#L12)). M5Unified drives it with its PCF8563 class ([M5Unified
  RTC_Class.inl](https://github.com/m5stack/M5Unified/blob/fb20bf98cf73416bf15e004cd4b2237972900f7d/src/utility/RTC_Class.inl#L103)). Modelled in m5emu.
- See also [PCF8563](../../rtc/pcf8563/README.md).

## Correctness

[Evidence](../../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (other bullets are kept):

- E4: 39 proofs reached it (31 with console checks, 34 with a golden picture) on 12 devices, of 47 on devices that carry it ([coverage](../../../../../docs/coverage.json)).
- E3: 3 unit tests here; not reviewed whether their expected values come from the datasheet or from the model.
- E3 (robustness): `tests/fuzz.rs` sends it any I2C transaction without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E5 ([driver oracle](../../../../../tests/driver-oracle/README.md), nightly): SensorLib and
  M5Unified set dates over month and leap boundaries, alarms and the timer.

## Datasheets

- No datasheet from the maker is linked.

## Reference drivers

- [M5Unified PCF8563_Class.inl](https://github.com/m5stack/M5Unified/blob/fb20bf98cf73416bf15e004cd4b2237972900f7d/src/utility/rtc/PCF8563_Class.inl)
- [ESPHome bm8563.cpp](https://github.com/esphome/esphome/blob/e7756d910d1228a6e7b5d4227cc49322ab385fee/esphome/components/bm8563/bm8563.cpp)
- [linux rtc-pcf8563.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/rtc/rtc-pcf8563.c)
