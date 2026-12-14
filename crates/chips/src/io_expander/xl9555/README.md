# XL9555

XINLUDA IO expander, I2C, I2C address 0x20-0x27.

## For the model

- 16-bit GPIO expander, eight registers: input 0/1, output 2/3, polarity 4/5, configuration 6/7 (TCA9555 clone).
- m5emu: not modelled.

## Datasheets

- No official datasheet from the maker linked yet.

## Reference drivers

- [esp-bsp: io_expander/esp_io_expander_tca95xx_16bit](https://github.com/espressif/esp-bsp/tree/master/components/io_expander/esp_io_expander_tca95xx_16bit)
- [SensorLib: src/ExtensionIOXL9555.hpp](https://github.com/lewisxhe/SensorLib/blob/master/src/ExtensionIOXL9555.hpp)

## Devices using it (3 families, 3 variants)

[alientek/atk_dnesp32s3](../../../../../devices/alientek/src/atk_dnesp32s3), [alientek/atk_dnesp32s3_box](../../../../../devices/alientek/src/atk_dnesp32s3_box), [alientek/atk_dnesp32s3_box2](../../../../../devices/alientek/src/atk_dnesp32s3_box2)
