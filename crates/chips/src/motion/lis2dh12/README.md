# LIS2DH12

STMicroelectronics IMU / motion, I2C, I2C address 0x18 or 0x19.

Modelled in m5emu: [mod.rs](mod.rs), with the LIS3DH (same WHO_AM_I 0x33) and the SC7A20 as variants.

## For the model

- Accelerometer.
- I2C address 0x18 (SA0 low) or 0x19 ([esp-iot-solution lis2dh12.h](https://github.com/espressif/esp-iot-solution/blob/11ba5269a35a5a37f1fdb9982352b26091bf7f94/components/sensors/imu/lis2dh12/include/lis2dh12.h#L139)).
- WHO_AM_I register 0x0F reads 0x33 ([lis2dh12.h](https://github.com/espressif/esp-iot-solution/blob/11ba5269a35a5a37f1fdb9982352b26091bf7f94/components/sensors/imu/lis2dh12/include/lis2dh12.h#L166-L171), [linux st_accel_core.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/iio/accel/st_accel_core.c#L113)).

## Known discrepancies

- Normal mode has 10 bits and low-power mode 8, the lower bits reading 0 (guess).
- ZYXDA sets at the ODR and clears when OUT_X_L is read; the temperature is the host's motion temperature (guess).
- FIFO, interrupts, click and activity detection are not modelled.

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: none: no proof runs on a device that carries it ([coverage](../../../../../docs/coverage.json)).
- E3: 2 unit tests in this directory; whether their expected values come from the datasheet or from the model is not reviewed yet.
- E3 (robustness): `tests/fuzz.rs` sends it any I2C transaction without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 3 entries under [Known discrepancies](#known-discrepancies).

## Datasheets

- [Datasheet (ST)](https://www.st.com/resource/en/datasheet/lis2dh12.pdf)

## Reference drivers

- [esp-iot-solution: imu/lis2dh12](https://github.com/espressif/esp-iot-solution/blob/11ba5269a35a5a37f1fdb9982352b26091bf7f94/components/sensors/imu/lis2dh12/lis2dh12.c)
- [linux: accel/st_accel_core.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/iio/accel/st_accel_core.c)

## Devices using it (2 families, 2 variants)

[magiclick/magiclick_2p4](../../../../../devices/magiclick/src/magiclick_2p4), [magiclick/magiclick_2p5](../../../../../devices/magiclick/src/magiclick_2p5)
