# BMI270

Bosch Sensortec IMU / motion, I2C, I2C address 0x68 (0x69 with SDO high).

## For the model

- 6-axis IMU. Modelled in m5emu.
- I2C address 0x68 / 0x69 ([bmi2_defs.h](https://github.com/boschsensortec/BMI270_SensorAPI/blob/41129fcfe39c583ee5462d79195741945d51c1fe/bmi2_defs.h#L264-L265)).
- CHIP_ID register 0x00 reads 0x24 ([bmi2_defs.h](https://github.com/boschsensortec/BMI270_SensorAPI/blob/41129fcfe39c583ee5462d79195741945d51c1fe/bmi2_defs.h#L200), [bmi270.h](https://github.com/boschsensortec/BMI270_SensorAPI/blob/41129fcfe39c583ee5462d79195741945d51c1fe/bmi270.h#L65), [linux](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/iio/imu/bmi270/bmi270_core.c#L26); BMI260 reads 0x27).
- Firmware writes an 8192-byte config blob ([bmi270.c](https://github.com/boschsensortec/BMI270_SensorAPI/blob/41129fcfe39c583ee5462d79195741945d51c1fe/bmi270.c#L51)) through INIT_CTRL 0x59, INIT_ADDR 0x5B and
  INIT_DATA 0x5E; INTERNAL_STATUS 0x21 then reports 0x01 = init OK ([bmi2_defs.h](https://github.com/boschsensortec/BMI270_SensorAPI/blob/41129fcfe39c583ee5462d79195741945d51c1fe/bmi2_defs.h#L213-L244),
  [BMI2_INIT_OK](https://github.com/boschsensortec/BMI270_SensorAPI/blob/41129fcfe39c583ee5462d79195741945d51c1fe/bmi2_defs.h#L1444), [M5Unified polls 0x21](https://github.com/m5stack/M5Unified/blob/fb20bf98cf73416bf15e004cd4b2237972900f7d/src/utility/imu/BMI270_Class.inl#L75)).
- PWR_CONF 0x7C, CMD 0x7E ([bmi2_defs.h](https://github.com/boschsensortec/BMI270_SensorAPI/blob/41129fcfe39c583ee5462d79195741945d51c1fe/bmi2_defs.h#L259-L261)).

## Known discrepancies

- The auxiliary interface: transfers complete at once (guess); data
  mode reads the attached chip when AUX data 0x04 is read, not at the AUX ODR.
- Not modelled: feature results (steps, gestures, motion), the INT pins, input-config frames and tags
  in the FIFO, the auxiliary sensor in the FIFO. The gyroscope's self-test takes 100 ms (guess).

## Correctness

[Evidence](../../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (other bullets are kept):

- E4: 44 proofs reached it (38 with console checks, 36 with a golden picture) on 18 devices, of 66 on devices that carry it ([coverage](../../../../../docs/coverage.json)).
- E3: 4 unit tests here; not reviewed whether their expected values come from the datasheet or from the model.
- E3 (robustness): `tests/fuzz.rs` sends it any I2C transaction without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 2 entries under [Known discrepancies](#known-discrepancies).
- E5 ([driver oracle](../../../../../tests/driver-oracle/README.md), nightly): Bosch's SensorAPI
  and M5Unified read every range, data ready, the FIFO with and without headers, the self-tests and
  the auxiliary interface.

## Datasheets

- [Datasheet (Bosch)](https://www.bosch-sensortec.com/media/boschsensortec/downloads/datasheets/bst-bmi270-ds000.pdf)

## Reference drivers

- [boschsensortec/BMI270_SensorAPI](https://github.com/boschsensortec/BMI270_SensorAPI/blob/41129fcfe39c583ee5462d79195741945d51c1fe/bmi2.c) (vendor API, defines in [bmi2_defs.h](https://github.com/boschsensortec/BMI270_SensorAPI/blob/41129fcfe39c583ee5462d79195741945d51c1fe/bmi2_defs.h))
- [M5Unified: BMI270_Class.inl](https://github.com/m5stack/M5Unified/blob/fb20bf98cf73416bf15e004cd4b2237972900f7d/src/utility/imu/BMI270_Class.inl) (what M5 firmware does, incl. the BMM150 behind the aux port)
- [linux: bmi270_core.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/iio/imu/bmi270/bmi270_core.c)
