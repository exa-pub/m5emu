# TCA9555

Texas Instruments IO expander, I2C, I2C address 0x20-0x27.

## For the model

- 16-bit GPIO expander, eight registers: input 0/1, output 2/3, polarity 4/5, configuration 6/7.
- m5emu: not modelled.

## Datasheets

- [Datasheet (TI)](https://www.ti.com/lit/ds/symlink/tca9555.pdf)

## Reference drivers

- [esp-bsp: io_expander/esp_io_expander_tca95xx_16bit](https://github.com/espressif/esp-bsp/tree/master/components/io_expander/esp_io_expander_tca95xx_16bit)
- [linux: gpio/gpio-pca953x.c](https://github.com/torvalds/linux/blob/master/drivers/gpio/gpio-pca953x.c)

## Devices using it (2 families, 2 variants)

[seeed/sensecap_watcher](../../../../../devices/seeed/src/sensecap_watcher), [waveshare/esp32_s3_audio_board](../../../../../devices/waveshare/src/esp32_s3_audio_board)
