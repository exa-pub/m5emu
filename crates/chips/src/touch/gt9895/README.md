# GT9895

Goodix Berlin-series touch controller, I2C. Modelled in [mod.rs](mod.rs): the firmware version block, checksummed events, clear, sleep.

## For the model

- I2C 0x5D or 0x14 ([SensorLib](https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/touch/TouchDrvGT9895.hpp#L37)); 0x5D on the T-Display-P4 ([xiaozhi](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/boards/lilygo/t-display-p4/t_display_p4_config.h#L210)).
- 32-bit register addresses ([linux](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/input/touchscreen/goodix_berlin_i2c.c#L21)): firmware version 0x010014, info 0x010070, command 0x010174, points 0x010308; product ID 0x9895 ([SensorLib](https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/touch/TouchDrvGT9895.hpp#L132)).
- m5emu: modelled.

## Known discrepancies

Guesses of the model:

- IDs other than the patch PID "9895" (ROM PID "BERLIN", sensor ID 0xFF as in SensorLib's
  log); the address is fixed by the board, the INT strap is not modelled.
- Finger type 0, width 0x10. An event per 10 ms scan while touched and one at a lift with no
  points; a new event only after the host cleared the last; a 1 ms falling INT pulse each.
- The sleep command stops events until reset; the IC information block (0x010070) reads 0.

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: none: no proof runs on a device that carries it ([coverage](../../../../../docs/coverage.json)).
- E3: 1 unit test in this directory; whether their expected values come from the datasheet or from the model is not reviewed yet.
- E3 (robustness): `tests/fuzz.rs` sends it any I2C transaction without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 3 entries under [Known discrepancies](#known-discrepancies).

## Datasheets

- No official datasheet from the maker linked yet.

## Reference drivers

- [SensorLib: TouchDrvGT9895.cpp](https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/touch/TouchDrvGT9895.cpp)
- [linux: goodix_berlin_core.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/input/touchscreen/goodix_berlin_core.c)

## Devices using it (1 families, 1 variants)

[lilygo/t_display_p4](../../../../../devices/lilygo/src/t_display_p4)
