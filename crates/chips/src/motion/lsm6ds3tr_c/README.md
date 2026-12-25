# LSM6DS3TR-C

STMicroelectronics IMU / motion, I2C, I2C address 0x6A or 0x6B.

## For the model

- 6-axis IMU. m5emu: [mod.rs](mod.rs): WHO_AM_I, the control registers, the output registers at the
  chosen scales, STATUS; no FIFO or interrupts.
- I2C address 0x6A (default) or 0x6B ([M5Unified LSM6DS3TRC_Class.hpp](https://github.com/m5stack/M5Unified/blob/fb20bf98cf73416bf15e004cd4b2237972900f7d/src/utility/imu/LSM6DS3TRC_Class.hpp#L15-L17)).
- WHO_AM_I register 0x0F reads 0x6A ([M5Unified](https://github.com/m5stack/M5Unified/blob/fb20bf98cf73416bf15e004cd4b2237972900f7d/src/utility/imu/LSM6DS3TRC_Class.hpp#L32), [linux st_lsm6dsx_core.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/iio/imu/st_lsm6dsx/st_lsm6dsx_core.c#L638-L653)); Linux lists
  LSM6DSL, LSM6DSM and ISM330DLC with the same value, so the ID alone does not tell them apart.

## Correctness

[Evidence](../../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (other bullets are kept):

- E4: 4 proofs reached it (4 with console checks, 3 with a golden picture) on 2 devices, of 4 on devices that carry it ([coverage](../../../../../docs/coverage.json)).
- E3: 2 unit tests here; not reviewed whether their expected values come from the datasheet or from the model.
- E3 (robustness): `tests/fuzz.rs` sends it any I2C transaction without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 1 guess marked in the code; none listed under Known discrepancies yet.
- E5 ([driver oracle](../../../../../tests/driver-oracle/README.md), nightly): M5Unified reads
  acceleration, rotation and temperature.

## Datasheets

- [Datasheet (ST)](https://www.st.com/resource/en/datasheet/lsm6ds3tr-c.pdf)

## Reference drivers

- [M5Unified: LSM6DS3TRC_Class.inl](https://github.com/m5stack/M5Unified/blob/fb20bf98cf73416bf15e004cd4b2237972900f7d/src/utility/imu/LSM6DS3TRC_Class.inl)
- [linux: st_lsm6dsx_core.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/iio/imu/st_lsm6dsx/st_lsm6dsx_core.c)
