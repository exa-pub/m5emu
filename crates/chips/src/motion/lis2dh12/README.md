# LIS2DH12

STMicroelectronics IMU / motion, I2C, I2C address 0x18 or 0x19.

## For the model

- Accelerometer; WHO_AM_I register 0x0F reads 0x33.
- m5emu: not modelled.

## Datasheets

- [Datasheet (ST)](https://www.st.com/resource/en/datasheet/lis2dh12.pdf)

## Reference drivers

- [esp-iot-solution: imu/lis2dh12](https://github.com/espressif/esp-iot-solution/tree/master/components/sensors/imu/lis2dh12)
- [linux: accel/st_accel_core.c](https://github.com/torvalds/linux/blob/master/drivers/iio/accel/st_accel_core.c)

## Devices using it (2 families, 2 variants)

[magiclick/magiclick_2p4](../../../../../devices/magiclick/src/magiclick_2p4), [magiclick/magiclick_2p5](../../../../../devices/magiclick/src/magiclick_2p5)
