# ICM-20948

TDK InvenSense IMU / motion, I2C, I2C address 0x68 or 0x69.

## For the model

- 9-axis IMU. m5emu: not modelled.
- I2C address 0x68 (AD0 low) or 0x69 ([ICM_20948_C.h](https://github.com/sparkfun/SparkFun_ICM-20948_ArduinoLibrary/blob/32cf0614bccf0d8cff32fbc4260097ac10e5b714/src/util/ICM_20948_C.h#L41-L42)).
- Four register banks selected by REG_BANK_SEL 0x7F; WHO_AM_I is bank 0 register 0x00 and reads 0xEA ([ICM_20948_REGISTERS.h](https://github.com/sparkfun/SparkFun_ICM-20948_ArduinoLibrary/blob/32cf0614bccf0d8cff32fbc4260097ac10e5b714/src/util/ICM_20948_REGISTERS.h#L20-L24), [ICM_20948_C.h](https://github.com/sparkfun/SparkFun_ICM-20948_ArduinoLibrary/blob/32cf0614bccf0d8cff32fbc4260097ac10e5b714/src/util/ICM_20948_C.h#L43)).
- The magnetometer is an AK09916 at 0x0C (WIA 0x4809) behind the chip's own I2C master ([ICM_20948_C.h](https://github.com/sparkfun/SparkFun_ICM-20948_ArduinoLibrary/blob/32cf0614bccf0d8cff32fbc4260097ac10e5b714/src/util/ICM_20948_C.h#L45-L46)).

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E0: not modelled; this directory documents the part for a future model.

## Datasheets

- [Datasheet (TDK)](https://invensense.tdk.com/wp-content/uploads/2016/06/DS-000189-ICM-20948-v1.3.pdf)

## Reference drivers

- [SparkFun ICM-20948 library: ICM_20948_C.c](https://github.com/sparkfun/SparkFun_ICM-20948_ArduinoLibrary/blob/32cf0614bccf0d8cff32fbc4260097ac10e5b714/src/util/ICM_20948_C.c)

## Devices using it (1 families, 1 variants)

[lilygo/t_display_p4](../../../../../devices/lilygo/src/t_display_p4)
