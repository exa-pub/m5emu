# QMA7981

QST IMU / motion, I2C, I2C address 0x12 or 0x13.

## For the model

- Accelerometer with step counter. m5emu: not modelled.
- I2C address 0x12 (AD0 low) or 0x13 ([nawotech qma7981.cpp](https://github.com/nawotech/qma7981-library/blob/4263571b438438f5242867e16e5224fb371d2f78/src/qma7981.cpp#L5-L8)).
- CHIP_ID register 0x00 ([qma7981.cpp](https://github.com/nawotech/qma7981-library/blob/4263571b438438f5242867e16e5224fb371d2f78/src/qma7981.cpp#L171-L174)); its value is (unverified).
- Data 0x01-0x06, step count 0x07/0x08, range 0x0F, bandwidth 0x10, power 0x11 ([Swadge qma7981.c](https://github.com/AEFeinstein/Super-2023-Swadge-FW/blob/6755896c2380330c8fe55c2e4a232bc0760d1dd1/components/hdw-qma6981/qma7981.c#L18-L32)).

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E0: not modelled; this directory documents the part for a future model.

## Datasheets

- No official datasheet from the maker linked yet.

## Reference drivers

- [nawotech/qma7981-library](https://github.com/nawotech/qma7981-library/blob/4263571b438438f5242867e16e5224fb371d2f78/src/qma7981.cpp)
- [Super-2023-Swadge-FW: qma7981.c](https://github.com/AEFeinstein/Super-2023-Swadge-FW/blob/6755896c2380330c8fe55c2e4a232bc0760d1dd1/components/hdw-qma6981/qma7981.c) (ESP-IDF driver)

## Devices using it (1 families, 1 variants)

[espressif/esp32_s3_eye](../../../../../devices/espressif/src/esp32_s3_eye)
