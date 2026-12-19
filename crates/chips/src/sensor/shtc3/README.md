# SHTC3

Sensirion environment / light sensor, I2C, I2C address 0x70.

Modelled in m5emu: [mod.rs](mod.rs), with the GXHTC3 as a variant.

## For the model

- Temperature/humidity, 16-bit commands, a CRC-8 after every data word.
- I2C address 0x70 ([Adafruit_SHTC3.h](https://github.com/adafruit/Adafruit_SHTC3/blob/c174a56477c3ebdf3cbf4342dc4c2bd20be581db/Adafruit_SHTC3.h#L27)).
- Commands: read ID 0xEFC8, soft reset 0x805D, sleep 0xB098, wake-up 0x3517 ([Adafruit_SHTC3.h](https://github.com/adafruit/Adafruit_SHTC3/blob/c174a56477c3ebdf3cbf4342dc4c2bd20be581db/Adafruit_SHTC3.h#L46-L49), [Mixly shtc3.py](https://github.com/mixly/Mixly_Arduino/blob/af671a5c115076833956c56b04acbfd58424205c/boards/default/micropython/build/lib/shtc3.py#L17-L24)); measure 0x7CA2 / 0x7866 (normal, stretch / no stretch), 0x6458 / 0x609C (low power) ([linux shtc1.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/hwmon/shtc1.c#L20-L28)).
- ID register: (id & 0x083F) == 0x0807 for SHTC3 ([shtc1.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/hwmon/shtc1.c#L32-L39)).

## Known discrepancies

- The ID register reads 0x0887 (guess; drivers check only the 0x083F mask).
- Asleep, the chip acknowledges its address, ignores every command but wake-up, and reads are not acknowledged (guess).
- With clock stretching the result is there at once (the stretch itself is not modelled).

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: 12 firmware proofs reached it (4 with console checks, 12 with a golden picture) on 9 devices, of 24 on devices that carry it ([coverage](../../../../../docs/coverage.json)): transfers of each proof's run that reached the model, recorded by `scripts/regress.py --coverage`.
- E3: 3 unit tests in this directory; whether their expected values come from the datasheet or from the model is not reviewed yet.
- E3 (robustness): `tests/fuzz.rs` sends it any I2C transaction without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 3 entries under [Known discrepancies](#known-discrepancies).

## Datasheets

- [Product page (Sensirion)](https://sensirion.com/products/catalog/SHTC3)

## Reference drivers

- [linux: hwmon/shtc1.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/hwmon/shtc1.c)
- [Adafruit_SHTC3](https://github.com/adafruit/Adafruit_SHTC3/blob/c174a56477c3ebdf3cbf4342dc4c2bd20be581db/Adafruit_SHTC3.cpp)

## Devices using it (9 families, 10 variants)

[waveshare/esp32_s3_epaper_1_54](../../../../../devices/waveshare/src/esp32_s3_epaper_1_54), [waveshare/esp32_s3_epaper_3_97](../../../../../devices/waveshare/src/esp32_s3_epaper_3_97), [waveshare/esp32_s3_rgb_matrix](../../../../../devices/waveshare/src/esp32_s3_rgb_matrix), [waveshare/esp32_s3_rlcd_4_2](../../../../../devices/waveshare/src/esp32_s3_rlcd_4_2), [mixgo/nova](../../../../../devices/mixgo/src/nova) (option), [waveshare/esp32_c5_touch_lcd_2_8](../../../../../devices/waveshare/src/esp32_c5_touch_lcd_2_8), [waveshare/esp32_c5_touch_lcd_3_5](../../../../../devices/waveshare/src/esp32_c5_touch_lcd_3_5), [waveshare/esp32_c6_epaper_1_54](../../../../../devices/waveshare/src/esp32_c6_epaper_1_54), [waveshare/esp32_c6_touch_lcd_2_8](../../../../../devices/waveshare/src/esp32_c6_touch_lcd_2_8)
