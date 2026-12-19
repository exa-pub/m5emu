# BMM350

Bosch Sensortec IMU / motion, I2C, I2C address 0x14-0x15.

## For the model

- Magnetometer. m5emu: not modelled.
- I2C address 0x14 (ADSEL low) or 0x15 ([bmm350_defs.h](https://github.com/boschsensortec/BMM350_SensorAPI/blob/3daf377ccaf589319c0d41af192105e9275987a2/bmm350_defs.h#L308-L311)).
- CHIP_ID register 0x00 reads 0x33 ([bmm350_defs.h](https://github.com/boschsensortec/BMM350_SensorAPI/blob/3daf377ccaf589319c0d41af192105e9275987a2/bmm350_defs.h#L121)).
- Every register read returns 2 dummy bytes before the data ([BMM350_DUMMY_BYTES](https://github.com/boschsensortec/BMM350_SensorAPI/blob/3daf377ccaf589319c0d41af192105e9275987a2/bmm350_defs.h#L313), [bmm350.c](https://github.com/boschsensortec/BMM350_SensorAPI/blob/3daf377ccaf589319c0d41af192105e9275987a2/bmm350.c#L353-L375)).
- Init reads trim data from OTP via OTP_CMD 0x50, then powers OTP off (0x80); PMU_CMD 0x06, CMD 0x7E (soft reset 0xB6) ([bmm350_defs.h](https://github.com/boschsensortec/BMM350_SensorAPI/blob/3daf377ccaf589319c0d41af192105e9275987a2/bmm350_defs.h#L281-L352)).

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E0: not modelled; this directory documents the part for a future model.
- 1 proof runs on devices that carry it without a model ([catalog](../../../../../docs/catalog.md#chips)): they show only that firmware gets by without it.

## Datasheets

- [Datasheet (Bosch)](https://www.bosch-sensortec.com/media/boschsensortec/downloads/datasheets/bst-bmm350-ds001.pdf)

## Reference drivers

- [boschsensortec/BMM350_SensorAPI](https://github.com/boschsensortec/BMM350_SensorAPI/blob/3daf377ccaf589319c0d41af192105e9275987a2/bmm350.c)
- [esp-iot-solution: magnetometer/bmm350](https://github.com/espressif/esp-iot-solution/blob/11ba5269a35a5a37f1fdb9982352b26091bf7f94/components/sensors/magnetometer/bmm350)

## Devices using it (1 families, 1 variants)

[espressif/esp_sensairshuttle](../../../../../devices/espressif/src/esp_sensairshuttle)
