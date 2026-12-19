# LSM6DS3TR-C

STMicroelectronics IMU / motion, I2C, I2C address 0x6A or 0x6B.

## For the model

- 6-axis IMU. m5emu: [mod.rs](mod.rs): WHO_AM_I, the control registers, the output registers at the chosen scales, STATUS; no FIFO or interrupts.
- I2C address 0x6A (default) or 0x6B ([M5Unified LSM6DS3TRC_Class.hpp](https://github.com/m5stack/M5Unified/blob/fb20bf98cf73416bf15e004cd4b2237972900f7d/src/utility/imu/LSM6DS3TRC_Class.hpp#L15-L17)).
- WHO_AM_I register 0x0F reads 0x6A ([M5Unified](https://github.com/m5stack/M5Unified/blob/fb20bf98cf73416bf15e004cd4b2237972900f7d/src/utility/imu/LSM6DS3TRC_Class.hpp#L32), [linux st_lsm6dsx_core.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/iio/imu/st_lsm6dsx/st_lsm6dsx_core.c#L638-L653)); Linux lists LSM6DSL, LSM6DSM and ISM330DLC with the same value, so the ID alone does not tell them apart.

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: 3 firmware proofs reached it (3 with console checks, 2 with a golden picture) on 2 devices, of 3 on devices that carry it ([coverage](../../../../../docs/coverage.json)): transfers of each proof's run that reached the model, recorded by `scripts/regress.py --coverage`.
- E3: 2 unit tests in this directory; whether their expected values come from the datasheet or from the model is not reviewed yet.
- E3 (robustness): `tests/fuzz.rs` sends it any I2C transaction without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 1 guess marked in the code; none listed under Known discrepancies yet.

## Datasheets

- [Datasheet (ST)](https://www.st.com/resource/en/datasheet/lsm6ds3tr-c.pdf)

## Reference drivers

- [M5Unified: LSM6DS3TRC_Class.inl](https://github.com/m5stack/M5Unified/blob/fb20bf98cf73416bf15e004cd4b2237972900f7d/src/utility/imu/LSM6DS3TRC_Class.inl)
- [linux: st_lsm6dsx_core.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/iio/imu/st_lsm6dsx/st_lsm6dsx_core.c)

## Devices using it (2 families, 2 variants)

[m5stack/corep4x](../../../../../devices/m5stack/src/corep4x), [seeed/reterminal_sticky](../../../../../devices/seeed/src/reterminal_sticky)
