# RX8130CE

Epson RTC with backup-battery switch, I2C, I2C address 0x32 ([M5Unified RX8130_Class.hpp](https://github.com/m5stack/M5Unified/blob/fb20bf98cf73416bf15e004cd4b2237972900f7d/src/utility/rtc/RX8130_Class.hpp#L15)).

Modelled in m5emu: [mod.rs](mod.rs).

## For the model

- BCD time 0x10-0x16, alarm 0x17-0x19, extension 0x1C, flag 0x1D (bit 1 = VLF), control 0x1E ([ESPHome rx8130.cpp](https://github.com/esphome/esphome/blob/e7756d910d1228a6e7b5d4227cc49322ab385fee/esphome/components/rx8130/rx8130.cpp#L8), [linux rtc-ds1307.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/rtc/rtc-ds1307.c#L117)).

## Known discrepancies

- The update interrupt (UF, UIE) is not modelled.
- The alarm is checked at the start of each minute; registers other than the calendar, alarm, timer, flags and controls are plain memory (guess).
- The countdown timer reloads from 1Ah/1Bh after reaching zero and the /IRQ output is a level, not the datasheet's pulse (guess).

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: 15 firmware proofs reached it (12 with console checks, 14 with a golden picture) on 7 devices, of 16 on devices that carry it ([coverage](../../../../../docs/coverage.json)): transfers of each proof's run that reached the model, recorded by `scripts/regress.py --coverage`.
- E3: 2 unit tests in this directory; whether their expected values come from the datasheet or from the model is not reviewed yet.
- E3 (robustness): `tests/fuzz.rs` sends it any I2C transaction without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 3 entries under [Known discrepancies](#known-discrepancies).

## Datasheets

- [Product page (Epson)](https://www5.epsondevice.com/en/products/rtc/rx8130ce.html)
- [RX8130CE_cn.pdf](https://m5stack-doc.oss-cn-shenzhen.aliyuncs.com/1132/RX8130CE_cn.pdf) (m5stack-doc.oss-cn-shenzhen.aliyuncs.com copy, from the research)

## Reference drivers

- [M5Unified RX8130_Class.inl](https://github.com/m5stack/M5Unified/blob/fb20bf98cf73416bf15e004cd4b2237972900f7d/src/utility/rtc/RX8130_Class.inl)
- [linux rtc-ds1307.c (rx_8130)](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/rtc/rtc-ds1307.c)
- [ESPHome rx8130.cpp](https://github.com/esphome/esphome/blob/e7756d910d1228a6e7b5d4227cc49322ab385fee/esphome/components/rx8130/rx8130.cpp)

## Devices using it (4 families, 4 variants)

[m5stack/chain_captain](../../../../../devices/m5stack/src/chain_captain), [m5stack/corep4x](../../../../../devices/m5stack/src/corep4x), [m5stack/stopwatch](../../../../../devices/m5stack/src/stopwatch), [m5stack/tab5](../../../../../devices/m5stack/src/tab5)
