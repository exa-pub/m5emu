# INA3221

Texas Instruments PMIC / charger / gauge, I2C, I2C address 0x40-0x43.

## For the model

- Three-channel current/voltage monitor (Core2 v1.1). Modelled in m5emu.

## Datasheets

- [Datasheet (TI)](https://www.ti.com/lit/ds/symlink/ina3221.pdf)

## Reference drivers

- [linux: hwmon/ina3221.c](https://github.com/torvalds/linux/blob/master/drivers/hwmon/ina3221.c)
- [M5Unified: power/INA3221_Class.inl](https://github.com/m5stack/M5Unified/blob/master/src/utility/power/INA3221_Class.inl)

## Devices using it (1 families, 1 variants)

[m5stack/core2](../../../../../devices/m5stack/src/core2) (option)
