# GT911

Goodix touch controller, I2C. Modelled in [mod.rs](mod.rs), with the GT1151 as a `Variant`;
`Gt911At` puts it on the bus at 0x5D and 0x14 and answers the address latched at reset.

## For the model

- I2C 0x5D, or 0x14 as backup ([esp-bsp](https://github.com/espressif/esp-bsp/blob/850ee485e9b03c32bc2a2bbc433dbfe98c132a6d/components/lcd_touch/esp_lcd_touch_gt911/include/esp_lcd_touch_gt911.h#L42)); the address is latched from INT during reset: INT high gives 0x14 ([linux](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/input/touchscreen/goodix.c#L787)).
- 16-bit registers: product ID "911" at 0x8140, status at 0x814E (bit 7 = buffer ready, host writes 0 to clear), 8-byte points from 0x814F, keys at 0x8093 ([esp-bsp](https://github.com/espressif/esp-bsp/blob/850ee485e9b03c32bc2a2bbc433dbfe98c132a6d/components/lcd_touch/esp_lcd_touch_gt911/esp_lcd_touch_gt911.c#L24), [linux](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/input/touchscreen/goodix.h#L53)).
- Config: 186 bytes from 0x8047 with an 8-bit checksum ([linux](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/input/touchscreen/goodix.c#L39)), so it ends at 0x8100 (checksum 0x80FF, "config fresh" 0x8100).
- m5emu: modelled — identity, configuration with checksum and "fresh", report and clear, the INT trigger modes, the address strap.

## Correctness

[Evidence](../../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (other bullets are kept):

- E4: 52 proofs reached it (39 with console checks, 52 with a golden picture) on 27 devices, of 57 on devices that carry it ([coverage](../../../../../docs/coverage.json)).
- E3: 6 unit tests here; not reviewed whether their expected values come from the datasheet or from the model.
- E3 (robustness): `tests/fuzz.rs` sends it any I2C transaction without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 8 entries under [Known discrepancies](#known-discrepancies).

## Datasheets

- [GT911_Datasheet.pdf](https://cdn.static.spotpear.com/uploads/picture/learn/ESP32/ESP32S3-MAX35-Only-Board/GT911_Datasheet.pdf) (cdn.static.spotpear.com copy, from the research)
- No official datasheet from the maker linked yet (the copies above are mirrors).

## Known discrepancies

Guesses of the model:

- The default configuration: version 0x41, the panel size as output maximum, five points,
  falling-edge INT, refresh 10 ms; firmware version 0x1060, vendor ID 0.
- A new report is made only after the host cleared the last one; a held finger is reported
  every refresh period, a lift once with no points. The buffer-ready bit is set at once (linux
  notes that on hardware it follows the interrupt by about 10 ms).
- In the edge modes INT pulses for 1 ms per report; in the level modes it is held while a
  report waits to be cleared.
- With INT not driven when reset ends, the address is 0x5D.
- The screen-off command (0x8040 = 5) silences reports until reset; waking by an INT pulse is
  not modelled. The X2Y and mirroring bits of the configuration are not modelled; the
  coordinates are scaled from the panel to the configured output maximum.
- GT1151: patch ID 01 00 00, mask ID 53 51 00, sensor ID 0; the report's footer is 0 and a
  checksum byte. Its 16-bit configuration checksum follows linux's loop, which includes the
  checksum's own high byte.
- The touch keys are read where esp-bsp reads them (0x8093), their value 1 while held.
- The controller latches its address from the board's pull on INT when the firmware releases its
  reset without driving the line.

## Reference drivers

- [esp-bsp: esp_lcd_touch_gt911](https://github.com/espressif/esp-bsp/tree/850ee485e9b03c32bc2a2bbc433dbfe98c132a6d/components/lcd_touch/esp_lcd_touch_gt911)
- [linux: goodix.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/input/touchscreen/goodix.c)
- [SensorLib: TouchDrvGT911.cpp](https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/touch/TouchDrvGT911.cpp)

## Devices using it (17 families, 17 variants)

[espressif/esp32_p4_function_ev_board](../../../../../devices/espressif/src/esp32_p4_function_ev_board), [m5stack/tab5](../../../../../devices/m5stack/src/tab5), [espressif/esp32_s3_box_3](../../../../../devices/espressif/src/esp32_s3_box_3) (option), [espressif/esp32_s3_korvo_2](../../../../../devices/espressif/src/esp32_s3_korvo_2) (option), [guition/jc1060p470](../../../../../devices/guition/src/jc1060p470), [rymcu/bigsmart](../../../../../devices/rymcu/src/bigsmart), [spotpear/tv](../../../../../devices/spotpear/src/tv), [waveshare/esp32_p4_86_panel](../../../../../devices/waveshare/src/esp32_p4_86_panel), [waveshare/esp32_p4_wifi6_touch_lcd](../../../../../devices/waveshare/src/esp32_p4_wifi6_touch_lcd), [waveshare/esp32_s3_touch_lcd_4_3c](../../../../../devices/waveshare/src/esp32_s3_touch_lcd_4_3c), [waveshare/esp32_s3_touch_lcd_4b](../../../../../devices/waveshare/src/esp32_s3_touch_lcd_4b), [waveshare/esp32_s3_touch_lcd_7c](../../../../../devices/waveshare/src/esp32_s3_touch_lcd_7c), [wireless_tag/wtp4c5mp07s](../../../../../devices/wireless_tag/src/wtp4c5mp07s), [chd/esp32_s3_box](../../../../../devices/chd/src/esp32_s3_box) (option), [guition/jc4827w543](../../../../../devices/guition/src/jc4827w543), [guition/jc4880p443](../../../../../devices/guition/src/jc4880p443), [seeed/reterminal_sticky](../../../../../devices/seeed/src/reterminal_sticky)
