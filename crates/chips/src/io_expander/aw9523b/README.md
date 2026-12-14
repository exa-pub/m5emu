# AW9523B

Awinic IO expander, I2C, I2C address 0x58-0x5B.

## For the model

- 16-bit GPIO expander with LED current drive; ID register 0x10 reads 0x23 (CoreS3).
- m5emu: not modelled.

## Datasheets

- No official datasheet from the maker linked yet.

## Reference drivers

- [esp-bsp: io_expander/esp_io_expander_aw9523](https://github.com/espressif/esp-bsp/tree/master/components/io_expander/esp_io_expander_aw9523)
- [linux: pinctrl/pinctrl-aw9523.c](https://github.com/torvalds/linux/blob/master/drivers/pinctrl/pinctrl-aw9523.c)

## Devices using it (3 families, 3 variants)

[m5stack/cores3](../../../../../devices/m5stack/src/cores3), [m5stack/stackchan](../../../../../devices/m5stack/src/stackchan), [alientek/atk_dnesp32s3_box3](../../../../../devices/alientek/src/atk_dnesp32s3_box3)
