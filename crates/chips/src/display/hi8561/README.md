# HI8561

Himax TDDI controller (display and touch), MIPI-DSI.

## For the model

- On the T-Display-P4: 540x1168, 2 DSI lanes at 1000 Mbps, touch on I2C 0x68 ([xiaozhi config](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/boards/lilygo/t-display-p4/t_display_p4_config.h#L181), [SensorLib](https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/touch/TouchDrvHI8561.hpp#L37)). Touch registers use 32-bit addresses (points at 0x20011123).
- RDID1/RDID2 (DAh, DBh) read 85h and 61h: LILYGO's drivers check them ([cpp_bus_driver hi8561.h](https://github.com/Llgok/cpp_bus_driver/blob/ff99314e37f125fe9f18b41340639f000c2f1e83/src/chip/mipi/hi8561.h#L119-L137), [esp-claw esp_lcd_hi8561.c](https://github.com/espressif/esp-claw/blob/e410e9ebbdbde78e414691907456a61d4b6905f0/application/edge_agent/boards/lilygo/lilygo_t_display_p4_v1/esp_lcd_hi8561.c#L237-L250)).
- m5emu: the display half is modelled in [mod.rs](mod.rs) as a DCS panel on MIPI-DSI; the touch half is not.

## Datasheets

- No official datasheet from the maker linked yet.

## Reference drivers

- [xiaozhi: t-display-p4/hi8561_driver.cc](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/boards/lilygo/t-display-p4/hi8561_driver.cc)
- [SensorLib: TouchDrvHI8561.cpp](https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/touch/TouchDrvHI8561.cpp)

## Devices using it (1 families, 1 variants)

[lilygo/t_display_p4](../../../../../devices/lilygo/src/t_display_p4)
