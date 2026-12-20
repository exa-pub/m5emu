# AXP2101

X-Powers PMIC (charger, DC-DC, LDOs, ADC, gauge), I2C, I2C address 0x34 ([XPowersLib
AXP2101Constants.h](https://github.com/lewisxhe/XPowersLib/blob/17132a58605034281a47c4015f0d4fe08de5ac57/src/REG/AXP2101Constants.h#L3)).

## For the model

- Chip ID: reg 0x03 reads 0x4A ([XPowersLib AXP2101Constants.h](https://github.com/lewisxhe/XPowersLib/blob/17132a58605034281a47c4015f0d4fe08de5ac57/src/REG/AXP2101Constants.h#L5), [M5Unified AXP2101_Class.inl](https://github.com/m5stack/M5Unified/blob/fb20bf98cf73416bf15e004cd4b2237972900f7d/src/utility/power/AXP2101_Class.inl#L37)).
- 5 DC-DC (voltage regs 0x82-0x86, enables 0x80) and 9 LDOs ALDO1-4, BLDO1-2, CPUSLDO, DLDO1-2
  (voltage regs 0x92-0x9A, enables 0x90-0x91) ([XPowersLib AXP2101Constants.h](https://github.com/lewisxhe/XPowersLib/blob/17132a58605034281a47c4015f0d4fe08de5ac57/src/REG/AXP2101Constants.h#L108)).
- Modelled in m5emu (the host-facing PowerChip trait).

## Correctness

[Evidence](../../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (other bullets are kept):

- E4: 45 proofs reached it (21 with console checks, 44 with a golden picture) on 23 devices, of 50 on devices that carry it ([coverage](../../../../../docs/coverage.json)).
- E3: 4 unit tests here; not reviewed whether their expected values come from the datasheet or from the model.
- E3 (robustness): `tests/fuzz.rs` sends it any I2C transaction without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.

## Datasheets

- [Datasheet v1.4 (whycan copy)](https://whycan.com/files/members/7106/AXP2101_Datasheet_V1.4.pdf)
- [Datasheet (Waveshare copy)](https://files.waveshare.com/wiki/common/X-power-AXP2101_SWcharge_V1.0.pdf)

## Reference drivers

- [XPowersLib XPowersAXP2101.tpp](https://github.com/lewisxhe/XPowersLib/blob/17132a58605034281a47c4015f0d4fe08de5ac57/src/XPowersAXP2101.tpp)
- [M5Unified AXP2101_Class.inl](https://github.com/m5stack/M5Unified/blob/fb20bf98cf73416bf15e004cd4b2237972900f7d/src/utility/power/AXP2101_Class.inl)
