# XL9555

XINLUDA IO expander, I2C, I2C address 0x20-0x27.

## For the model

- 16-bit GPIO expander with the TCA9555 register map. m5emu: not modelled.
- I2C address 0x20-0x27 ([SensorLib IoExpanderXL9555.hpp](https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/expander/IoExpanderXL9555.hpp#L46-L67)); ATK boards use 0x20 ([xiaozhi atk_dnesp32s3.cc](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/boards/alientek/atk-dnesp32s3/atk_dnesp32s3.cc#L71)).
- Input 0x00/0x01, output 0x02/0x03, polarity 0x04/0x05, configuration 0x06/0x07 ([SensorLib](https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/expander/IoExpanderXL9555.hpp#L360-L367)). xiaozhi writes config 0x06=0x03, 0x07=0xF0, then sets outputs by read-modify-write of 0x02/0x03 ([atk_dnesp32s3.cc](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/boards/alientek/atk-dnesp32s3/atk_dnesp32s3.cc#L18-L41)).

## Datasheets

- No official datasheet from the maker linked yet.

## Reference drivers

- [SensorLib: expander/IoExpanderXL9555.hpp](https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/expander/IoExpanderXL9555.hpp)
- [esp-bsp: esp_io_expander_tca95xx_16bit](https://github.com/espressif/esp-bsp/blob/850ee485e9b03c32bc2a2bbc433dbfe98c132a6d/components/io_expander/esp_io_expander_tca95xx_16bit/esp_io_expander_tca95xx_16bit.c)

## Devices using it (3 families, 3 variants)

[alientek/atk_dnesp32s3](../../../../../devices/alientek/src/atk_dnesp32s3), [alientek/atk_dnesp32s3_box](../../../../../devices/alientek/src/atk_dnesp32s3_box), [alientek/atk_dnesp32s3_box2](../../../../../devices/alientek/src/atk_dnesp32s3_box2)
