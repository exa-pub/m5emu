# MPU6886

TDK InvenSense IMU / motion, I2C, I2C address 0x68.

## For the model

- 6-axis IMU. Modelled in m5emu.
- I2C address 0x68 ([M5Unified MPU6886_Class.hpp](https://github.com/m5stack/M5Unified/blob/fb20bf98cf73416bf15e004cd4b2237972900f7d/src/utility/imu/MPU6886_Class.hpp#L82)).
- WHO_AM_I register 0x75 reads 0x19; M5Unified also accepts the MPU6050 and MPU9250 IDs there
  ([hpp](https://github.com/m5stack/M5Unified/blob/fb20bf98cf73416bf15e004cd4b2237972900f7d/src/utility/imu/MPU6886_Class.hpp#L14-L18), [inl](https://github.com/m5stack/M5Unified/blob/fb20bf98cf73416bf15e004cd4b2237972900f7d/src/utility/imu/MPU6886_Class.inl#L30-L32)).
- PWR_MGMT_1 0x6B, PWR_MGMT_2 0x6C ([hpp](https://github.com/m5stack/M5Unified/blob/fb20bf98cf73416bf15e004cd4b2237972900f7d/src/utility/imu/MPU6886_Class.hpp#L41-L42)).

## Correctness

[Evidence](../../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (other bullets are kept):

- E4: 22 proofs reached it (14 with console checks, 20 with a golden picture) on 11 devices, of 24 on devices that carry it ([coverage](../../../../../docs/coverage.json)).
- E3: 1 unit test here; not reviewed whether their expected values come from the datasheet or from the model.
- E3 (robustness): `tests/fuzz.rs` sends it any I2C transaction without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E5 ([driver oracle](../../../../../tests/driver-oracle/README.md), nightly): M5Unified reads
  acceleration, rotation and temperature.

## Datasheets

- No datasheet from the maker is linked.

## Reference drivers

- [M5Unified: imu/MPU6886_Class.inl](https://github.com/m5stack/M5Unified/blob/fb20bf98cf73416bf15e004cd4b2237972900f7d/src/utility/imu/MPU6886_Class.inl)
