# TT21100

Parade touch controller, I2C. Modelled in [mod.rs](mod.rs): length-prefixed reports without a register pointer, power save.

## For the model

- I2C 0x24 ([esp-bsp](https://github.com/espressif/esp-bsp/blob/850ee485e9b03c32bc2a2bbc433dbfe98c132a6d/components/lcd_touch/esp_lcd_touch_tt21100/include/esp_lcd_touch_tt21100.h#L39)).
- No register pointer on reads: the host reads a 2-byte little-endian length, then that many bytes; length 14 is a button report, otherwise a 7-byte header plus 10 bytes per touch ([esp-bsp](https://github.com/espressif/esp-bsp/blob/850ee485e9b03c32bc2a2bbc433dbfe98c132a6d/components/lcd_touch/esp_lcd_touch_tt21100/esp_lcd_touch_tt21100.c#L207)). Power save is a write to 16-bit register 0x0500.
- m5emu: modelled.

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: 7 firmware proofs reached it (2 with console checks, 7 with a golden picture) on 3 devices, of 8 on devices that carry it ([coverage](../../../../../docs/coverage.json)): transfers of each proof's run that reached the model, recorded by `scripts/regress.py --coverage`.
- E3: 4 unit tests in this directory; whether their expected values come from the datasheet or from the model is not reviewed yet.
- E3 (robustness): `tests/fuzz.rs` sends it any I2C transaction without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 4 entries under [Known discrepancies](#known-discrepancies).

## Datasheets

- No official datasheet from the maker linked yet.

## Known discrepancies

Guesses of the model:

- The empty report is the length 2 alone; report ID 0x01; time stamp in 100 µs.
- A report is used up once one read transaction has covered all of it; while a finger is down
  the next scan (10 ms) makes a new one; a lift is one report with no records.
- INT is held low while a report waits to be read.
- Power save (0x0500 = 0x01 0x08) stops reports; button reports (length 14) are never made.

## Reference drivers

- [esp-bsp: esp_lcd_touch_tt21100](https://github.com/espressif/esp-bsp/tree/850ee485e9b03c32bc2a2bbc433dbfe98c132a6d/components/lcd_touch/esp_lcd_touch_tt21100)
- [LovyanGFX: Touch_TT21xxx.inl](https://github.com/lovyan03/LovyanGFX/blob/6b09d5c3bec906ad1b4b736ef5bb0060f097cdf9/src/lgfx/v1/touch/Touch_TT21xxx.inl)

## Devices using it (3 families, 3 variants)

[espressif/esp32_s3_box](../../../../../devices/espressif/src/esp32_s3_box), [espressif/esp32_s3_box_3](../../../../../devices/espressif/src/esp32_s3_box_3), [espressif/esp32_s3_korvo_2](../../../../../devices/espressif/src/esp32_s3_korvo_2)
