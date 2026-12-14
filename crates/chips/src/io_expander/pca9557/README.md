# PCA9557

NXP IO expander, I2C, I2C address 0x18-0x1F.

## For the model

- 8-bit GPIO expander with the TCA9554 register layout, but polarity resets to 0xF0 and there is no interrupt.
- m5emu: not modelled.

## Datasheets

- [Datasheet (NXP)](https://www.nxp.com/docs/en/data-sheet/PCA9557.pdf)

## Reference drivers

- [linux: gpio/gpio-pca953x.c](https://github.com/torvalds/linux/blob/master/drivers/gpio/gpio-pca953x.c)

## Devices using it (3 families, 3 variants)

[lckfb/szpi_esp32_s3](../../../../../devices/lckfb/src/szpi_esp32_s3), [rymcu/bigsmart](../../../../../devices/rymcu/src/bigsmart), [zhengchen/ai_camera](../../../../../devices/zhengchen/src/ai_camera)
