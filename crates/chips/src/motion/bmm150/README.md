# BMM150

Bosch Sensortec IMU / motion, I2C, I2C address 0x10-0x13.

Modelled in m5emu: [mod.rs](mod.rs), standalone or behind the BMI270's auxiliary interface (see
[bmi270](../bmi270/mod.rs)).

## For the model

- Magnetometer.
- I2C address 0x10 (default) to 0x13, set by CSB/SDO ([bmm150_defs.h](https://github.com/boschsensortec/BMM150_SensorAPI/blob/0dce0617873cda1f6d51f6b7b961fdc2641e0c7c/bmm150_defs.h#L162-L165)).
- CHIP_ID register 0x40 reads 0x32 ([bmm150_defs.h](https://github.com/boschsensortec/BMM150_SensorAPI/blob/0dce0617873cda1f6d51f6b7b961fdc2641e0c7c/bmm150_defs.h#L148), [linux](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/iio/magnetometer/bmc150_magn.c#L34-L35)); drivers first set bit 0 of
  POWER_CONTROL 0x4B (suspend to sleep, 3 ms start-up) and only then read the ID ([bmm150.c](https://github.com/boschsensortec/BMM150_SensorAPI/blob/0dce0617873cda1f6d51f6b7b961fdc2641e0c7c/bmm150.c#L575-L584),
  [linux](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/iio/magnetometer/bmc150_magn.c#L51-L52)). That the ID reads 0x00 while suspended is (unverified).
- OP_MODE 0x4C, data from 0x42 ([bmm150_defs.h](https://github.com/boschsensortec/BMM150_SensorAPI/blob/0dce0617873cda1f6d51f6b7b961fdc2641e0c7c/bmm150_defs.h#L179-L183)).

## Known discrepancies

- The trim values are made up, chosen so that Bosch's compensation and M5Unified's fixed 0.3 µT/LSB
  scale agree to 0.3 %; RHALL reads dig_xyz1.
- Registers read 0x00 while suspended, except POWER_CONTROL (guess; the README above marks the
  suspended chip ID unverified).
- DRDY clears when 0x42 is read; a forced measurement completes at once; interrupts and
  thresholds are not modelled (guess); the advanced self-test's coil moves Z by 105 µT (guess).

## Correctness

[Evidence](../../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (other bullets are kept):

- E4: none: 13 proofs on devices that carry it, and none reached it ([coverage](../../../../../docs/coverage.json)).
- E3: 3 unit tests here; not reviewed whether their expected values come from the datasheet or from the model.
- E3 (robustness): `tests/fuzz.rs` sends it any I2C transaction without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 3 entries under [Known discrepancies](#known-discrepancies).
- E5 ([driver oracle](../../../../../tests/driver-oracle/README.md), nightly): Bosch's SensorAPI
  and M5Unified read the field, alone and behind the BMI270, and run the self-tests.

## Datasheets

- [Datasheet (Bosch)](https://www.bosch-sensortec.com/media/boschsensortec/downloads/datasheets/bst-bmm150-ds001.pdf)

## Reference drivers

- [boschsensortec/BMM150_SensorAPI](https://github.com/boschsensortec/BMM150_SensorAPI/blob/0dce0617873cda1f6d51f6b7b961fdc2641e0c7c/bmm150.c)
- [M5Unified: BMM150_Class.inl](https://github.com/m5stack/M5Unified/blob/fb20bf98cf73416bf15e004cd4b2237972900f7d/src/utility/imu/BMM150_Class.inl)
- [linux: bmc150_magn.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/iio/magnetometer/bmc150_magn.c)
