# SHT40

Sensirion environment / light sensor, I2C, I2C address 0x44.

Modelled in m5emu: [mod.rs](mod.rs) (SHT40/41/45).

## For the model

- Temperature/humidity; one-byte commands, a CRC-8 (poly 0x31, init 0xFF) after every word.
- I2C address 0x44 or 0x45 (depends on the part variant) ([SensirionI2cSht4x.h](https://github.com/Sensirion/arduino-i2c-sht4x/blob/1b3de6d360785cc293af35d9fcb798dd825fa4f0/src/SensirionI2cSht4x.h#L47-L48)).
- Measure high precision 0xFD (6-byte reply, about 8.2 ms), soft reset 0x94, heater commands 0x39/0x32/0x2F/0x24/0x1E/0x15 ([linux sht4x.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/hwmon/sht4x.c#L27-L48)).

## Known discrepancies

- Medium and lowest precision take 4.5 and 1.7 ms (guess; Sensirion's driver waits 5 and 2 ms).
- The heater does not warm what the sensor reports; the serial number is made up (guess).

## Datasheets

- [Product page (Sensirion)](https://sensirion.com/products/catalog/SHT40)

## Reference drivers

- [linux: hwmon/sht4x.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/hwmon/sht4x.c)
- [Sensirion arduino-i2c-sht4x](https://github.com/Sensirion/arduino-i2c-sht4x/blob/1b3de6d360785cc293af35d9fcb798dd825fa4f0/src/SensirionI2cSht4x.cpp)

## Devices using it (1 families, 1 variants)

[seeed/reterminal_sticky](../../../../../devices/seeed/src/reterminal_sticky)
