# AXP2101

X-Powers PMIC (charger, DC-DC, LDOs, ADC, gauge), I2C, I2C address 0x34 ([XPowersLib
AXP2101Constants.h](https://github.com/lewisxhe/XPowersLib/blob/17132a58605034281a47c4015f0d4fe08de5ac57/src/REG/AXP2101Constants.h#L3)).

## For the model

- Chip ID: reg 0x03 reads 0x4A ([XPowersLib AXP2101Constants.h](https://github.com/lewisxhe/XPowersLib/blob/17132a58605034281a47c4015f0d4fe08de5ac57/src/REG/AXP2101Constants.h#L5), [M5Unified AXP2101_Class.inl](https://github.com/m5stack/M5Unified/blob/fb20bf98cf73416bf15e004cd4b2237972900f7d/src/utility/power/AXP2101_Class.inl#L37)).
- 5 DC-DC (voltage regs 0x82-0x86, enables 0x80) and 9 LDOs ALDO1-4, BLDO1-2, CPUSLDO, DLDO1-2
  (voltage regs 0x92-0x9A, enables 0x90-0x91) ([XPowersLib AXP2101Constants.h](https://github.com/lewisxhe/XPowersLib/blob/17132a58605034281a47c4015f0d4fe08de5ac57/src/REG/AXP2101Constants.h#L108)).
  The LDOs step 100 mV from 0.5 V; CPUSLDO steps 50 mV from 0.5 V to 1.4 V (REG 98,
  [datasheet V1.4](https://github.com/lewisxhe/XPowersLib/blob/17132a58605034281a47c4015f0d4fe08de5ac57/datasheet/AXP2101_Datasheet_V1.4_en.pdf)
  §6.13.2.83, p. 55). DLDO2 (REG 9A) steps 100 mV as XPowersLib and the datasheet's electrical
  characteristics say; the datasheet's register table says 50 mV (unresolved).
- Modelled in m5emu (the host-facing PowerChip trait).

## Known discrepancies

- Not modelled: the software restart (REG 10h bit 1 and REG 22h bit 0), the watchdog, the power-on and
  power-off source registers, sleep; the ADC answers whether or not a channel is enabled (guess).
- CPUSLDO's codes above 10010 (1.40 V) are taken as 1.4 V: the datasheet's table ends at 10011
  for 1.40 V, which does not fit its 50 mV step.

## Correctness

[Evidence](../../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (other bullets are kept):

- E4: 47 proofs reached it (44 with console checks, 45 with a golden picture) on 23 devices, of 52 on devices that carry it ([coverage](../../../../../docs/coverage.json)).
- E3: 7 unit tests here; not reviewed whether their expected values come from the datasheet or from the model.
- E3 (robustness): `tests/fuzz.rs` sends it any I2C transaction without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 2 entries under [Known discrepancies](#known-discrepancies).
- E5 ([driver oracle](../../../../../tests/driver-oracle/README.md), nightly): XPowersLib and
  M5Unified set and read every rail, the charger, the cell, the key and the interrupts.

## Datasheets

- [Datasheet v1.4 (whycan copy)](https://whycan.com/files/members/7106/AXP2101_Datasheet_V1.4.pdf)
- [Datasheet (Waveshare copy)](https://files.waveshare.com/wiki/common/X-power-AXP2101_SWcharge_V1.0.pdf)

## Reference drivers

- [XPowersLib XPowersAXP2101.tpp](https://github.com/lewisxhe/XPowersLib/blob/17132a58605034281a47c4015f0d4fe08de5ac57/src/XPowersAXP2101.tpp)
- [M5Unified AXP2101_Class.inl](https://github.com/m5stack/M5Unified/blob/fb20bf98cf73416bf15e004cd4b2237972900f7d/src/utility/power/AXP2101_Class.inl)
