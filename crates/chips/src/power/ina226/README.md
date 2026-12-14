# INA226

Texas Instruments PMIC / charger / gauge, I2C, I2C address 0x40-0x4F.

## For the model

- Current/voltage monitor.
- m5emu: not modelled.

## Datasheets

- [Datasheet (TI)](https://www.ti.com/lit/ds/symlink/ina226.pdf)

## Reference drivers

- [linux: hwmon/ina2xx.c](https://github.com/torvalds/linux/blob/master/drivers/hwmon/ina2xx.c)
- [M5Unified: power/INA226_Class.inl](https://github.com/m5stack/M5Unified/blob/master/src/utility/power/INA226_Class.inl)

## Devices using it (2 families, 2 variants)

[m5stack/stackchan](../../../../../devices/m5stack/src/stackchan), [m5stack/tab5](../../../../../devices/m5stack/src/tab5)
