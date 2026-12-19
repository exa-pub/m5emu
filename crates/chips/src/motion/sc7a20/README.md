# SC7A20

Silan IMU / motion, I2C, I2C address 0x18 or 0x19.

Modelled in m5emu by the [LIS2DH12 model](../lis2dh12/mod.rs) ([mod.rs](mod.rs) selects the variant).

## For the model

- Accelerometer with a LIS2DH-compatible register map.
- WHO_AM_I register 0x0F reads 0x11 (LIS2DH12: 0x33) ([linux st_accel_core.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/iio/accel/st_accel_core.c#L1246-L1253), [Mixly sc7a20.py](https://github.com/mixly/Mixly_Arduino/blob/af671a5c115076833956c56b04acbfd58424205c/boards/default/micropython/build/lib/sc7a20.py#L15-L33)).
- I2C address 0x19 in Mixly ([sc7a20.py](https://github.com/mixly/Mixly_Arduino/blob/af671a5c115076833956c56b04acbfd58424205c/boards/default/micropython/build/lib/sc7a20.py#L14)); 0x18 with SA0 low is (unverified).

## Known discrepancies

- ±16 g scales at 128 steps per g as Mixly reads it; the rest as the LIS2DH12 model, guesses included.

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), baseline of the phase-1 audit (2026-12-19):

- E4: 1 firmware proof (0 with console checks, 1 with a golden picture) on 1 device that carry it ([catalog](../../../../../docs/catalog.md#chips)). Not instrumented: a proof may never address the chip, and goldens were recorded from the emulator.
- E3: 2 unit tests of the shared model ([lis2dh12](../lis2dh12)); none for this variant.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 1 entry under [Known discrepancies](#known-discrepancies).

## Datasheets

- No official datasheet from the maker linked yet.

## Reference drivers

- [linux: accel/st_accel_core.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/iio/accel/st_accel_core.c) (treats it as a LIS2DH)
- [Mixly: sc7a20.py](https://github.com/mixly/Mixly_Arduino/blob/af671a5c115076833956c56b04acbfd58424205c/boards/default/micropython/build/lib/sc7a20.py)

## Devices using it (3 families, 3 variants)

[alientek/atk_dnesp32s3_box2](../../../../../devices/alientek/src/atk_dnesp32s3_box2), [alientek/atk_dnesp32s3_box3](../../../../../devices/alientek/src/atk_dnesp32s3_box3), [dfrobot/unihiker_k10](../../../../../devices/dfrobot/src/unihiker_k10)
