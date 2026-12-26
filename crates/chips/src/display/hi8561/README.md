# HI8561

Himax TDDI controller (display and touch), MIPI-DSI.

## For the model

- On the T-Display-P4: 540x1168, 2 DSI lanes at 1000 Mbps, touch on I2C 0x68 ([xiaozhi config](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/boards/lilygo/t-display-p4/t_display_p4_config.h#L181),
  [SensorLib](https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/touch/TouchDrvHI8561.hpp#L37)).
- RDID1/RDID2 (DAh, DBh) read 85h and 61h: LILYGO's drivers check them ([cpp_bus_driver hi8561.h](https://github.com/Llgok/cpp_bus_driver/blob/ff99314e37f125fe9f18b41340639f000c2f1e83/src/chip/mipi/hi8561.h#L119-L137),
  [esp-claw esp_lcd_hi8561.c](https://github.com/espressif/esp-claw/blob/e410e9ebbdbde78e414691907456a61d4b6905f0/application/edge_agent/boards/lilygo/lilygo_t_display_p4_v1/esp_lcd_hi8561.c#L237-L250)).
- Touch: the host reads and writes the touch firmware's memory by 32-bit address, through a
  backdoor or a runtime frame ([cpp_bus_driver hi8561_touch.cpp L708-L811](https://github.com/Llgok/cpp_bus_driver/blob/d451556effacd85dd59eb82f248e54a5c05c1f39/src/chip/i2c/touch/hi8561_touch.cpp#L708-L811));
  the ready word, the section tables and the coordinate report at 0x20011120 are laid out in
  ERAM ([hi8561_touch.cpp L16-L49, L392-L415, L527-L706](https://github.com/Llgok/cpp_bus_driver/blob/d451556effacd85dd59eb82f248e54a5c05c1f39/src/chip/i2c/touch/hi8561_touch.cpp#L16-L49),
  [SensorLib TouchDrvHI8561.hpp L94-L110](https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/touch/TouchDrvHI8561.hpp#L94-L110),
  [esp-claw esp_lcd_touch_hi8561.c](https://github.com/espressif/esp-claw/blob/e410e9ebbdbde78e414691907456a61d4b6905f0/application/edge_agent/boards/lilygo/lilygo_t_display_p4_v1/esp_lcd_touch_hi8561.c#L18-L66)).
  The frames and the memory map are described at the top of [touch.rs](touch.rs).
- TCH_RESET_N resets the touch block, TCH_ATTN (active low) says coordinates are ready (datasheet
  section 9.8).
- m5emu: the display half is a DCS panel on MIPI-DSI ([mod.rs](mod.rs)); the touch half is
  [touch.rs](touch.rs) (`chips::touch::hi8561`).
- In video mode MADCTL (36h) still turns the picture: D1 the sources (left and right), D0 the gates
  (top and bottom) (datasheet p. 149).

## Known discrepancies

- Touch half: LILYGO's drivers check only the ready word, the section counts' bounds and the
  coordinate report's address (0x20011120). Guesses: where the other DSRAM sections lie and how
  long the sections are, the section counts (5, 2), the channel counts (18 × 36), zeros for the
  firmware's own data, ready as soon as reset ends, a report per 10 ms scan while touched and one
  at the lift, contacts packed from slot 0 with unused slots FFh, pressure 40h, no gestures, a 1 ms
  ATTN pulse per report.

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
