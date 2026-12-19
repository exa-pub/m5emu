# HI8561

Himax TDDI controller (display and touch), MIPI-DSI.

## For the model

- On the T-Display-P4: 540x1168, 2 DSI lanes at 1000 Mbps, touch on I2C 0x68 ([xiaozhi config](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/boards/lilygo/t-display-p4/t_display_p4_config.h#L181), [SensorLib](https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/touch/TouchDrvHI8561.hpp#L37)).
- RDID1/RDID2 (DAh, DBh) read 85h and 61h: LILYGO's drivers check them ([cpp_bus_driver hi8561.h](https://github.com/Llgok/cpp_bus_driver/blob/ff99314e37f125fe9f18b41340639f000c2f1e83/src/chip/mipi/hi8561.h#L119-L137), [esp-claw esp_lcd_hi8561.c](https://github.com/espressif/esp-claw/blob/e410e9ebbdbde78e414691907456a61d4b6905f0/application/edge_agent/boards/lilygo/lilygo_t_display_p4_v1/esp_lcd_hi8561.c#L237-L250)).
- Touch: the host reads the touch firmware's memory by 32-bit address. `F3, address (big-endian), 03` then a read is a backdoor read; `F2 AA F0 0F 55 68` / `F2 AA 88 00 00 00` enter and leave the backdoor mode; `address, length` (big-endian) then a read, or followed by data, is a runtime read or write ([cpp_bus_driver hi8561_touch.cpp L708-L811](https://github.com/Llgok/cpp_bus_driver/blob/d451556effacd85dd59eb82f248e54a5c05c1f39/src/chip/i2c/touch/hi8561_touch.cpp#L708-L811)).
- Touch memory: ERAM (4 KiB at 0x20011000) starts with A55Ah once ready, then the DSRAM and ESRAM section tables (count, then 8-byte address/length entries at 0x20011004 and 0x200110D0); ESRAM section 1 is the coordinate report at 0x20011120: count, sequence, gesture, ten 5-byte contacts (X, Y big-endian, pressure; FFFF FFFF 00 is an edge touch), five state bytes; DSRAM sections 1, 3 and 4 hold the resolution and channel counts, the host settings and the debug block ([hi8561_touch.cpp L16-L49, L392-L415, L527-L706](https://github.com/Llgok/cpp_bus_driver/blob/d451556effacd85dd59eb82f248e54a5c05c1f39/src/chip/i2c/touch/hi8561_touch.cpp#L16-L49), [SensorLib TouchDrvHI8561.hpp L94-L110](https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/touch/TouchDrvHI8561.hpp#L94-L110), [esp-claw esp_lcd_touch_hi8561.c](https://github.com/espressif/esp-claw/blob/e410e9ebbdbde78e414691907456a61d4b6905f0/application/edge_agent/boards/lilygo/lilygo_t_display_p4_v1/esp_lcd_touch_hi8561.c#L18-L66)).
- TCH_RESET_N resets the touch block, TCH_ATTN (active low) says coordinates are ready (datasheet section 9.8).
- m5emu: the display half is a DCS panel on MIPI-DSI ([mod.rs](mod.rs)); the touch half is [touch.rs](touch.rs) (`chips::touch::hi8561`). Guesses: where the DSRAM sections lie and how long the sections are, the section counts (5, 2), the channel counts (18 × 36), zeros for the firmware's own data, ready as soon as reset ends, a report per 10 ms scan while touched and one at the lift, contacts packed from slot 0 with unused slots FFh, pressure 40h, no gestures, a 1 ms ATTN pulse per report.

## Known discrepancies

- Touch half: LILYGO's drivers check only the ready word, the section counts' bounds and the
  coordinate report's address (0x20011120); where the other sections lie, their lengths, the channel
  counts, the scan rate (10 ms), the pressure byte and the ATTN pulse are guesses, and gestures are
  not reported.

## Correctness

[Evidence](../../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (other bullets are kept):

- E4: 6 proofs reached it (6 with console checks, 6 with a golden picture) on 1 device, of 6 on devices that carry it ([coverage](../../../../../docs/coverage.json)).
- E3: 4 unit tests here; not reviewed whether their expected values come from the datasheet or from the model.
- E3 (robustness): `tests/fuzz.rs` sends it any I2C transaction without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 1 entry under [Known discrepancies](#known-discrepancies).

## Datasheets

- [HI8561 preliminary datasheet V0.00 (LILYGO's T-Display-P4 repository)](https://github.com/Xinyuan-LilyGO/T-Display-P4/blob/56d80c2912f7a09ce6f8398aaabe3a5db46d5d7c/docs/HI8561_Preliminary%20_DS_V0.00_20230511.pdf)

## Reference drivers

- [cpp_bus_driver: chip/i2c/touch/hi8561_touch.cpp](https://github.com/Llgok/cpp_bus_driver/blob/d451556effacd85dd59eb82f248e54a5c05c1f39/src/chip/i2c/touch/hi8561_touch.cpp) (LILYGO's, as LilygoBox v1.2.4 pins it)
- [esp-claw: lilygo_t_display_p4_v1/esp_lcd_touch_hi8561.c](https://github.com/espressif/esp-claw/blob/e410e9ebbdbde78e414691907456a61d4b6905f0/application/edge_agent/boards/lilygo/lilygo_t_display_p4_v1/esp_lcd_touch_hi8561.c)
- [xiaozhi: t-display-p4/hi8561_driver.cc](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/boards/lilygo/t-display-p4/hi8561_driver.cc)
- [SensorLib: TouchDrvHI8561.cpp](https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/touch/TouchDrvHI8561.cpp)

## Devices using it (1 families, 1 variants)

[lilygo/t_display_p4](../../../../../devices/lilygo/src/t_display_p4)
