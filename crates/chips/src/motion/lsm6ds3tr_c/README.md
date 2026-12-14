# LSM6DS3TR-C

STMicroelectronics IMU / motion, I2C, I2C address 0x6A or 0x6B.

## For the model

- 6-axis IMU; WHO_AM_I register 0x0F reads 0x6A.
- m5emu: not modelled.

## Datasheets

- [Datasheet (ST)](https://www.st.com/resource/en/datasheet/lsm6ds3tr-c.pdf)

## Reference drivers

- [M5Unified: imu/LSM6DS3TRC_Class.inl](https://github.com/m5stack/M5Unified/blob/master/src/utility/imu/LSM6DS3TRC_Class.inl)
- [linux: st_lsm6dsx/st_lsm6dsx_core.c](https://github.com/torvalds/linux/blob/master/drivers/iio/imu/st_lsm6dsx/st_lsm6dsx_core.c)

## Devices using it (2 families, 2 variants)

[m5stack/corep4x](../../../../../devices/m5stack/src/corep4x), [seeed/reterminal_sticky](../../../../../devices/seeed/src/reterminal_sticky)
