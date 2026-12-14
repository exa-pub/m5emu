# MPU6886

TDK InvenSense IMU / motion, I2C, I2C address 0x68.

## For the model

- 6-axis IMU (Core2 v1.0, StickC, Gray); WHO_AM_I register 0x75 reads 0x19. Modelled in m5emu.

## Datasheets

- No official datasheet from the maker linked yet.

## Reference drivers

- [M5Unified: imu/MPU6886_Class.inl](https://github.com/m5stack/M5Unified/blob/master/src/utility/imu/MPU6886_Class.inl)

## Devices using it (3 families, 3 variants)

[m5stack/atommatrix_echo_base](../../../../../devices/m5stack/src/atommatrix_echo_base), [m5stack/atoms3_echo_base](../../../../../devices/m5stack/src/atoms3_echo_base), [m5stack/core2](../../../../../devices/m5stack/src/core2) (option)
