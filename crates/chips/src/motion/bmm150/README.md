# BMM150

Bosch Sensortec IMU / motion, I2C, I2C address 0x10-0x13.

## For the model

- Magnetometer; chip ID register 0x40 reads 0x32 once the power bit (0x4B) is set.
- m5emu: not modelled.

## Datasheets

- [Datasheet (Bosch)](https://www.bosch-sensortec.com/media/boschsensortec/downloads/datasheets/bst-bmm150-ds001.pdf)

## Reference drivers

- [boschsensortec/BMM150_SensorAPI](https://github.com/boschsensortec/BMM150_SensorAPI)
- [esp-iot-solution: magnetometer/bmm150](https://github.com/espressif/esp-iot-solution/tree/master/components/sensors/magnetometer/bmm150)
- [M5Unified: imu/BMM150_Class.inl](https://github.com/m5stack/M5Unified/blob/master/src/utility/imu/BMM150_Class.inl)
- [linux: magnetometer/bmc150_magn.c](https://github.com/torvalds/linux/blob/master/drivers/iio/magnetometer/bmc150_magn.c)

## Devices using it (4 families, 4 variants)

[m5stack/cores3](../../../../../devices/m5stack/src/cores3), [m5stack/stackchan](../../../../../devices/m5stack/src/stackchan), [espressif/esp_mosaico](../../../../../devices/espressif/src/esp_mosaico), [m5stack/atoms3r_cam_m12_echo_base](../../../../../devices/m5stack/src/atoms3r_cam_m12_echo_base) (option)
