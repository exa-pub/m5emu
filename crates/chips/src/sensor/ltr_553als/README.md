# LTR-553ALS

Lite-On environment / light sensor, I2C, I2C address 0x23.

## For the model

- Ambient light and proximity (CoreS3).
- m5emu: not modelled.

## Datasheets

- No official datasheet from the maker linked yet.

## Reference drivers

- [SensorLib: src/SensorLTR553.hpp](https://github.com/lewisxhe/SensorLib/blob/master/src/SensorLTR553.hpp)
- [linux: light/ltr501.c](https://github.com/torvalds/linux/blob/master/drivers/iio/light/ltr501.c)

## Devices using it (4 families, 4 variants)

[m5stack/cores3](../../../../../devices/m5stack/src/cores3), [m5stack/stackchan](../../../../../devices/m5stack/src/stackchan), [lilygo/t_display_s3_pro_mvsr_lora](../../../../../devices/lilygo/src/t_display_s3_pro_mvsr_lora), [mixgo/nova](../../../../../devices/mixgo/src/nova)
