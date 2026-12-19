# CW2017

CellWise fuel gauge, I2C, I2C address 0x63 ([ESPHome](https://github.com/esphome/esphome/blob/e7756d910d1228a6e7b5d4227cc49322ab385fee/esphome/components/cw2017/sensor.py#L40)).

## For the model

- Registers: 0x00 version, 0x02 cell voltage (14 bits), 0x04 state of charge, 0x08 mode (0x00 normal, 0x30 sleep), 0x0B SOC alert, 0x10 battery profile ([ESPHome cw2017.cpp](https://github.com/esphome/esphome/blob/e7756d910d1228a6e7b5d4227cc49322ab385fee/esphome/components/cw2017/cw2017.cpp#L16)).
- m5emu: modelled with its own cell ([mod.rs](mod.rs)).

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: 1 firmware proof reached it (1 with console checks, 1 with a golden picture) on 1 device, of 1 on devices that carry it ([coverage](../../../../../docs/coverage.json)): transfers of each proof's run that reached the model, recorded by `scripts/regress.py --coverage`.
- E3: 1 unit test in this directory; whether their expected values come from the datasheet or from the model is not reviewed yet.
- E3 (robustness): `tests/fuzz.rs` sends it any I2C transaction without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 1 guess marked in the code; none listed under Known discrepancies yet.

## Datasheets

- No official datasheet from the maker linked yet.

## Reference drivers

- [ESPHome cw2017.cpp](https://github.com/esphome/esphome/blob/e7756d910d1228a6e7b5d4227cc49322ab385fee/esphome/components/cw2017/cw2017.cpp)

## Devices using it (1 families, 1 variants)

[folotoy/ai_passport](../../../../../devices/folotoy/src/ai_passport)
