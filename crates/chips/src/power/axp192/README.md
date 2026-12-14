# AXP192

X-Powers PMIC / charger / gauge, I2C, I2C address 0x34.

## For the model

- PMIC (Core2 v1.0, StickC); chip ID register 0x03 reads 0x03. Modelled in m5emu.

## Datasheets

- [Datasheet (M5Stack copy)](https://m5stack.oss-cn-shenzhen.aliyuncs.com/resource/docs/datasheet/core/AXP192_datasheet_en.pdf)
- No official datasheet from the maker linked yet (the copies above are mirrors).

## Reference drivers

- [XPowersLib: src/XPowersAXP192.tpp](https://github.com/lewisxhe/XPowersLib/blob/master/src/XPowersAXP192.tpp)
- [M5Unified: power/AXP192_Class.inl](https://github.com/m5stack/M5Unified/blob/master/src/utility/power/AXP192_Class.inl)
- [linux: mfd/axp20x.c](https://github.com/torvalds/linux/blob/master/drivers/mfd/axp20x.c)

## Devices using it (1 families, 1 variants)

[m5stack/core2](../../../../../devices/m5stack/src/core2)
