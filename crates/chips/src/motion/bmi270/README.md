# BMI270

Bosch Sensortec IMU / motion, I2C, I2C address 0x68 (0x69).

## For the model

- 6-axis IMU; chip ID register 0x00 reads 0x24. Firmware uploads an 8 KB config blob before the sensor runs (INTERNAL_STATUS 0x21 then reports init OK). Modelled in m5emu.

## Datasheets

- [Datasheet (Bosch)](https://www.bosch-sensortec.com/media/boschsensortec/downloads/datasheets/bst-bmi270-ds000.pdf)

## Reference drivers

- [boschsensortec/BMI270_SensorAPI](https://github.com/boschsensortec/BMI270_SensorAPI)
- [esp-bsp: sensors/bmi270](https://github.com/espressif/esp-bsp/tree/master/components/sensors/bmi270)
- [M5Unified: imu/BMI270_Class.inl](https://github.com/m5stack/M5Unified/blob/master/src/utility/imu/BMI270_Class.inl)
- [linux: bmi270/bmi270_core.c](https://github.com/torvalds/linux/blob/master/drivers/iio/imu/bmi270/bmi270_core.c)

## Devices using it (17 families, 17 variants)

[espressif/esp_vocat](../../../../../devices/espressif/src/esp_vocat), [espressif/sparkbot](../../../../../devices/espressif/src/sparkbot), [m5stack/atoms3r_cam_m12_echo_base](../../../../../devices/m5stack/src/atoms3r_cam_m12_echo_base), [m5stack/atoms3r_echo_base](../../../../../devices/m5stack/src/atoms3r_echo_base), [m5stack/atoms3r_echo_pyramid](../../../../../devices/m5stack/src/atoms3r_echo_pyramid), [m5stack/chain_captain](../../../../../devices/m5stack/src/chain_captain), [m5stack/cores3](../../../../../devices/m5stack/src/cores3), [m5stack/stackchan](../../../../../devices/m5stack/src/stackchan), [m5stack/sticks3](../../../../../devices/m5stack/src/sticks3), [m5stack/stopwatch](../../../../../devices/m5stack/src/stopwatch), [m5stack/tab5](../../../../../devices/m5stack/src/tab5), [espressif/esp_mosaico](../../../../../devices/espressif/src/esp_mosaico), [espressif/esp_sensairshuttle](../../../../../devices/espressif/src/esp_sensairshuttle), [espressif/esp_spot](../../../../../devices/espressif/src/esp_spot), [m5stack/atommatrix_echo_base](../../../../../devices/m5stack/src/atommatrix_echo_base) (option), [m5stack/cardputer](../../../../../devices/m5stack/src/cardputer), [m5stack/core2](../../../../../devices/m5stack/src/core2)
