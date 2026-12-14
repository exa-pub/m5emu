# GT9895

Goodix Berlin-series touch controller, I2C.

## For the model

- I2C 0x5D or 0x14 ([SensorLib](https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/touch/TouchDrvGT9895.hpp#L37)); 0x5D on the T-Display-P4 ([xiaozhi](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/boards/lilygo/t-display-p4/t_display_p4_config.h#L210)).
- 32-bit register addresses ([linux](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/input/touchscreen/goodix_berlin_i2c.c#L21)): firmware version 0x010014, info 0x010070, command 0x010174, points 0x010308; product ID 0x9895 ([SensorLib](https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/touch/TouchDrvGT9895.hpp#L132)).
- m5emu: not modelled.

## Datasheets

- No official datasheet from the maker linked yet.

## Reference drivers

- [SensorLib: TouchDrvGT9895.cpp](https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/touch/TouchDrvGT9895.cpp)
- [linux: goodix_berlin_core.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/input/touchscreen/goodix_berlin_core.c)

## Devices using it (1 families, 1 variants)

[lilygo/t_display_p4](../../../../../devices/lilygo/src/t_display_p4)
