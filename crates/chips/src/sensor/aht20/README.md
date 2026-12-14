# AHT20

Aosong environment / light sensor, I2C, I2C address 0x38.

## For the model

- Temperature/humidity; trigger 0xAC 0x33 0x00, read 6-7 bytes.
- m5emu: not modelled.

## Datasheets

- No official datasheet from the maker linked yet.

## Reference drivers

- [esp-iot-solution: humiture/aht20](https://github.com/espressif/esp-iot-solution/tree/master/components/sensors/humiture/aht20)
- [linux: hwmon/aht10.c](https://github.com/torvalds/linux/blob/master/drivers/hwmon/aht10.c)

## Devices using it (3 families, 3 variants)

[dfrobot/unihiker_k10](../../../../../devices/dfrobot/src/unihiker_k10), [futureproofhomes/satellite1](../../../../../devices/futureproofhomes/src/satellite1), [mixgo/nova](../../../../../devices/mixgo/src/nova)
