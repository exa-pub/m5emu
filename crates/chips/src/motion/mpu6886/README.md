# MPU6886

TDK InvenSense IMU / motion, I2C, I2C address 0x68.

## For the model

- 6-axis IMU (Core2 v1.0, StickC, Gray). Modelled in m5emu.
- I2C address 0x68 ([M5Unified MPU6886_Class.hpp](https://github.com/m5stack/M5Unified/blob/fb20bf98cf73416bf15e004cd4b2237972900f7d/src/utility/imu/MPU6886_Class.hpp#L82)).
- WHO_AM_I register 0x75 reads 0x19; M5Unified also accepts the MPU6050 and MPU9250 IDs there ([hpp](https://github.com/m5stack/M5Unified/blob/fb20bf98cf73416bf15e004cd4b2237972900f7d/src/utility/imu/MPU6886_Class.hpp#L14-L18), [inl](https://github.com/m5stack/M5Unified/blob/fb20bf98cf73416bf15e004cd4b2237972900f7d/src/utility/imu/MPU6886_Class.inl#L30-L32)).
- PWR_MGMT_1 0x6B, PWR_MGMT_2 0x6C ([hpp](https://github.com/m5stack/M5Unified/blob/fb20bf98cf73416bf15e004cd4b2237972900f7d/src/utility/imu/MPU6886_Class.hpp#L41-L42)).

## Datasheets

- No official datasheet from the maker linked yet.

## Reference drivers

- [M5Unified: imu/MPU6886_Class.inl](https://github.com/m5stack/M5Unified/blob/fb20bf98cf73416bf15e004cd4b2237972900f7d/src/utility/imu/MPU6886_Class.inl)

## Devices using it (3 families, 3 variants)

[m5stack/atommatrix_echo_base](../../../../../devices/m5stack/src/atommatrix_echo_base), [m5stack/atoms3_echo_base](../../../../../devices/m5stack/src/atoms3_echo_base), [m5stack/core2](../../../../../devices/m5stack/src/core2) (option)
