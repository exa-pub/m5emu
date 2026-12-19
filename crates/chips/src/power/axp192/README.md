# AXP192

X-Powers PMIC (charger, DC-DC, LDOs, ADC, gauge), I2C, I2C address 0x34 ([XPowersLib AXP192Constants.h](https://github.com/lewisxhe/XPowersLib/blob/17132a58605034281a47c4015f0d4fe08de5ac57/src/REG/AXP192Constants.h#L3)).

## For the model

- Chip ID: reg 0x03 reads 0x03 ([XPowersLib AXP192Constants.h](https://github.com/lewisxhe/XPowersLib/blob/17132a58605034281a47c4015f0d4fe08de5ac57/src/REG/AXP192Constants.h#L5), [M5Unified AXP192_Class.inl](https://github.com/m5stack/M5Unified/blob/fb20bf98cf73416bf15e004cd4b2237972900f7d/src/utility/power/AXP192_Class.inl#L33)). Used on Core2 v1.0 and StickC.
- M5Unified tells AXP192 from AXP2101 by this register alone (0x03 vs 0x4A) ([M5Unified Power_Class.inl](https://github.com/m5stack/M5Unified/blob/fb20bf98cf73416bf15e004cd4b2237972900f7d/src/utility/Power_Class.inl#L1186)).
- Modelled in m5emu.

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: 15 firmware proofs reached it (7 with console checks, 11 with a golden picture) on 4 devices, of 15 on devices that carry it ([coverage](../../../../../docs/coverage.json)): transfers of each proof's run that reached the model, recorded by `scripts/regress.py --coverage`.
- E3: 6 unit tests in this directory; whether their expected values come from the datasheet or from the model is not reviewed yet.
- E3 (robustness): `tests/fuzz.rs` sends it any I2C transaction without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.

## Datasheets

- [Datasheet (M5Stack copy)](https://m5stack.oss-cn-shenzhen.aliyuncs.com/resource/docs/datasheet/core/AXP192_datasheet_en.pdf)
- No official datasheet from the maker linked yet (the copies above are mirrors).

## Reference drivers

- [XPowersLib XPowersAXP192.tpp](https://github.com/lewisxhe/XPowersLib/blob/17132a58605034281a47c4015f0d4fe08de5ac57/src/XPowersAXP192.tpp)
- [M5Unified AXP192_Class.inl](https://github.com/m5stack/M5Unified/blob/fb20bf98cf73416bf15e004cd4b2237972900f7d/src/utility/power/AXP192_Class.inl)
- [linux axp20x.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/mfd/axp20x.c)

## Devices using it (1 families, 1 variants)

[m5stack/core2](../../../../../devices/m5stack/src/core2)
