# ICM-42607-P

TDK InvenSense IMU / motion, I2C, I2C address 0x68 or 0x69.

## For the model

- 6-axis IMU of the ICM-42670 family (ESP32-S3-BOX-3). m5emu: not modelled.
- I2C address 0x68 (AD0 low) or 0x69 ([esp-bsp icm42670.h](https://github.com/espressif/esp-bsp/blob/850ee485e9b03c32bc2a2bbc433dbfe98c132a6d/components/sensors/icm42670/include/icm42670.h#L15-L16)).
- WHO_AM_I register 0x75 reads 0x60 (ICM-42670-P reads 0x67) ([esp-bsp icm42670.c](https://github.com/espressif/esp-bsp/blob/850ee485e9b03c32bc2a2bbc433dbfe98c132a6d/components/sensors/icm42670/icm42670.c#L24-L28), [linux inv_icm42607.h](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/iio/imu/inv_icm42607/inv_icm42607.h#L368-L370)).
- SIGNAL_PATH_RESET 0x02, accel data from 0x0B, PWR_MGMT0 0x1F ([linux inv_icm42607.h](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/iio/imu/inv_icm42607/inv_icm42607.h#L178-L231)).

## Datasheets

- No official datasheet from the maker linked yet.

## Reference drivers

- [esp-bsp: sensors/icm42670/icm42670.c](https://github.com/espressif/esp-bsp/blob/850ee485e9b03c32bc2a2bbc433dbfe98c132a6d/components/sensors/icm42670/icm42670.c) (what the BOX BSP runs)
- [linux: inv_icm42607](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/iio/imu/inv_icm42607/inv_icm42607_core.c)

## Devices using it (2 families, 2 variants)

[espressif/esp32_s3_box](../../../../../devices/espressif/src/esp32_s3_box), [espressif/esp32_s3_box_3](../../../../../devices/espressif/src/esp32_s3_box_3)
