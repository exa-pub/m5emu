# BMI270

Bosch Sensortec IMU / motion, I2C, I2C address 0x68 (0x69 with SDO high).

## For the model

- 6-axis IMU. Modelled in m5emu.
- I2C address 0x68 / 0x69 ([bmi2_defs.h](https://github.com/boschsensortec/BMI270_SensorAPI/blob/41129fcfe39c583ee5462d79195741945d51c1fe/bmi2_defs.h#L264-L265)).
- CHIP_ID register 0x00 reads 0x24 ([bmi2_defs.h](https://github.com/boschsensortec/BMI270_SensorAPI/blob/41129fcfe39c583ee5462d79195741945d51c1fe/bmi2_defs.h#L200), [bmi270.h](https://github.com/boschsensortec/BMI270_SensorAPI/blob/41129fcfe39c583ee5462d79195741945d51c1fe/bmi270.h#L65), [linux](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/iio/imu/bmi270/bmi270_core.c#L26); BMI260 reads 0x27).
- Firmware writes an 8192-byte config blob ([bmi270.c](https://github.com/boschsensortec/BMI270_SensorAPI/blob/41129fcfe39c583ee5462d79195741945d51c1fe/bmi270.c#L51)) through INIT_CTRL 0x59, INIT_ADDR 0x5B and INIT_DATA 0x5E; INTERNAL_STATUS 0x21 then reports 0x01 = init OK ([bmi2_defs.h](https://github.com/boschsensortec/BMI270_SensorAPI/blob/41129fcfe39c583ee5462d79195741945d51c1fe/bmi2_defs.h#L213-L244), [BMI2_INIT_OK](https://github.com/boschsensortec/BMI270_SensorAPI/blob/41129fcfe39c583ee5462d79195741945d51c1fe/bmi2_defs.h#L1444), [M5Unified polls 0x21](https://github.com/m5stack/M5Unified/blob/fb20bf98cf73416bf15e004cd4b2237972900f7d/src/utility/imu/BMI270_Class.inl#L75)).
- PWR_CONF 0x7C, CMD 0x7E ([bmi2_defs.h](https://github.com/boschsensortec/BMI270_SensorAPI/blob/41129fcfe39c583ee5462d79195741945d51c1fe/bmi2_defs.h#L259-L261)).

## Known discrepancies

- The auxiliary interface: 2- and 6-byte burst codes are guesses; transfers complete at once; data mode reads the attached chip when AUX data 0x04 is read, not at the AUX ODR.

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: 43 firmware proofs reached it (28 with console checks, 35 with a golden picture) on 18 devices, of 59 on devices that carry it ([coverage](../../../../../docs/coverage.json)): transfers of each proof's run that reached the model, recorded by `scripts/regress.py --coverage`.
- E3: 3 unit tests in this directory; whether their expected values come from the datasheet or from the model is not reviewed yet.
- E3 (robustness): `tests/fuzz.rs` sends it any I2C transaction without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 1 entry under [Known discrepancies](#known-discrepancies).

## Datasheets

- [Datasheet (Bosch)](https://www.bosch-sensortec.com/media/boschsensortec/downloads/datasheets/bst-bmi270-ds000.pdf)

## Reference drivers

- [boschsensortec/BMI270_SensorAPI](https://github.com/boschsensortec/BMI270_SensorAPI/blob/41129fcfe39c583ee5462d79195741945d51c1fe/bmi2.c) (vendor API, defines in [bmi2_defs.h](https://github.com/boschsensortec/BMI270_SensorAPI/blob/41129fcfe39c583ee5462d79195741945d51c1fe/bmi2_defs.h))
- [M5Unified: BMI270_Class.inl](https://github.com/m5stack/M5Unified/blob/fb20bf98cf73416bf15e004cd4b2237972900f7d/src/utility/imu/BMI270_Class.inl) (what M5 firmware does, incl. the BMM150 behind the aux port)
- [linux: bmi270_core.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/iio/imu/bmi270/bmi270_core.c)

## Devices using it (17 families, 17 variants)

[espressif/esp_vocat](../../../../../devices/espressif/src/esp_vocat), [espressif/sparkbot](../../../../../devices/espressif/src/sparkbot), [m5stack/atoms3r_cam_m12_echo_base](../../../../../devices/m5stack/src/atoms3r_cam_m12_echo_base), [m5stack/atoms3r_echo_base](../../../../../devices/m5stack/src/atoms3r_echo_base), [m5stack/atoms3r_echo_pyramid](../../../../../devices/m5stack/src/atoms3r_echo_pyramid), [m5stack/chain_captain](../../../../../devices/m5stack/src/chain_captain), [m5stack/cores3](../../../../../devices/m5stack/src/cores3), [m5stack/stackchan](../../../../../devices/m5stack/src/stackchan), [m5stack/sticks3](../../../../../devices/m5stack/src/sticks3), [m5stack/stopwatch](../../../../../devices/m5stack/src/stopwatch), [m5stack/tab5](../../../../../devices/m5stack/src/tab5), [espressif/esp_mosaico](../../../../../devices/espressif/src/esp_mosaico), [espressif/esp_sensairshuttle](../../../../../devices/espressif/src/esp_sensairshuttle), [espressif/esp_spot](../../../../../devices/espressif/src/esp_spot), [m5stack/atommatrix_echo_base](../../../../../devices/m5stack/src/atommatrix_echo_base) (option), [m5stack/cardputer](../../../../../devices/m5stack/src/cardputer), [m5stack/core2](../../../../../devices/m5stack/src/core2)
