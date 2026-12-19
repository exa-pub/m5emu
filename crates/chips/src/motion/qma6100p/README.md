# QMA6100P

QST IMU / motion, I2C, I2C address 0x12 or 0x13.

## For the model

- Accelerometer. m5emu: a stub ([mod.rs](mod.rs)).
- I2C address 0x12 (AD0 low) or 0x13; WHO_AM_I register 0x00 reads 0x90 ([esp-bsp qma6100p.h](https://github.com/espressif/esp-bsp/blob/850ee485e9b03c32bc2a2bbc433dbfe98c132a6d/components/qma6100p/include/qma6100p.h#L21-L23), [qma6100p.c](https://github.com/espressif/esp-bsp/blob/850ee485e9b03c32bc2a2bbc433dbfe98c132a6d/components/qma6100p/qma6100p.c#L18)).
- Data from 0x01, range 0x0F, PWR_MGMT 0x11, NVM_LOAD 0x33 ([qma6100p.c](https://github.com/espressif/esp-bsp/blob/850ee485e9b03c32bc2a2bbc433dbfe98c132a6d/components/qma6100p/qma6100p.c#L18-L22)).

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: 1 firmware proof reached it (1 with console checks, 1 with a golden picture) on 1 device, of 1 on devices that carry it ([coverage](../../../../../docs/coverage.json)): transfers of each proof's run that reached the model, recorded by `scripts/regress.py --coverage`.
- E3: 1 unit test in this directory; whether their expected values come from the datasheet or from the model is not reviewed yet.
- E3 (robustness): `tests/fuzz.rs` sends it any I2C transaction without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 1 guess marked in the code; none listed under Known discrepancies yet.
- The model is a stub: it answers enough for firmware to go on, nothing more.

## Datasheets

- No official datasheet from the maker linked yet.

## Reference drivers

- [esp-bsp: components/qma6100p](https://github.com/espressif/esp-bsp/blob/850ee485e9b03c32bc2a2bbc433dbfe98c132a6d/components/qma6100p/qma6100p.c)

## Devices using it (1 families, 1 variants)

[cyberai/vocat](../../../../../devices/cyberai/src/vocat)
