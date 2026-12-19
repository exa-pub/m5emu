# AHT20

Aosong environment / light sensor, I2C, I2C address 0x38.

Modelled in m5emu: [mod.rs](mod.rs), with the AHT30 as a variant.

## For the model

- Temperature/humidity, no registers: command bytes only.
- I2C address 0x38 (0x39 with the address pin high) ([esp-iot-solution aht20.h](https://github.com/espressif/esp-iot-solution/blob/11ba5269a35a5a37f1fdb9982352b26091bf7f94/components/sensors/humiture/aht20/include/aht20.h#L18-L20)).
- Commands: init/calibrate 0xBE, soft reset 0xBA, trigger 0xAC 0x33 0x00 ([linux aht10.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/hwmon/aht10.c#L36-L40), [L174](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/hwmon/aht10.c#L174)); measurement takes about 80 ms ([L29](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/hwmon/aht10.c#L29)).
- Read returns status, 5 data bytes and (AHT20) a CRC-8 (poly 0x31) byte, 7 in all; status bit 7 = busy, bit 3 = calibrated ([aht10.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/hwmon/aht10.c#L15-L18), [L47-L49](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/hwmon/aht10.c#L47-L49)).

## Known discrepancies

- A fresh chip reads status 0x18 (calibrated, bit 4 set as esp-iot-solution expects) (guess).
- Initialise takes 10 ms and soft reset 20 ms, reading busy meanwhile; values are taken when the 80 ms conversion ends (guess).

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: 1 firmware proof reached it (1 with console checks, 0 with a golden picture) on 1 device, of 2 on devices that carry it ([coverage](../../../../../docs/coverage.json)): transfers of each proof's run that reached the model, recorded by `scripts/regress.py --coverage`.
- E3: 2 unit tests in this directory; whether their expected values come from the datasheet or from the model is not reviewed yet.
- E3 (robustness): `tests/fuzz.rs` sends it any I2C transaction without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 2 entries under [Known discrepancies](#known-discrepancies).

## Datasheets

- No official datasheet from the maker linked yet.

## Reference drivers

- [linux: hwmon/aht10.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/hwmon/aht10.c)
- [esp-iot-solution: humiture/aht20](https://github.com/espressif/esp-iot-solution/blob/11ba5269a35a5a37f1fdb9982352b26091bf7f94/components/sensors/humiture/aht20/aht20.c)

## Devices using it (3 families, 3 variants)

[dfrobot/unihiker_k10](../../../../../devices/dfrobot/src/unihiker_k10), [futureproofhomes/satellite1](../../../../../devices/futureproofhomes/src/satellite1), [mixgo/nova](../../../../../devices/mixgo/src/nova)
