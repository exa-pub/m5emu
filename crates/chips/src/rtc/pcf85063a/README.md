# PCF85063A

NXP RTC, I2C, I2C address 0x51 ([ESPHome](https://github.com/esphome/esphome/blob/e7756d910d1228a6e7b5d4227cc49322ab385fee/esphome/components/pcf85063/time.py#L19)).

Modelled in m5emu: [mod.rs](mod.rs), with the PCF85063TP (no alarm or timer) as a variant.

## For the model

- Control 0x00-0x01, offset 0x02, RAM byte 0x03, BCD time from 0x04 (seconds bit 7 = OS flag), alarm 0x0B-0x0F, timer value 0x10, timer mode 0x11 ([linux rtc-pcf85063.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/rtc/rtc-pcf85063.c#L38)).

## Known discrepancies

- The register pointer wraps from the last register (11h, TP: 0Ah) to 00h (guess).
- The software reset (58h to Control_1) sets the calendar to 2000-01-01 00:00:00 with OS set, disables the alarms and sets the timer mode to 18h (guess, not checked against the datasheet).
- MI / HMI set TF every minute / half-minute and assert INT by themselves (guess); the pulse mode TI_TP is treated as the level mode.
- The offset register is stored but does not change the rate; CLKOUT is not produced.
- An impossible date written field by field is kept until the next second, then rolls over into the next month.

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: 34 firmware proofs reached it (10 with console checks, 32 with a golden picture) on 27 devices, of 97 on devices that carry it ([coverage](../../../../../docs/coverage.json)): transfers of each proof's run that reached the model, recorded by `scripts/regress.py --coverage`.
- E3: 4 unit tests in this directory; whether their expected values come from the datasheet or from the model is not reviewed yet.
- E3 (robustness): `tests/fuzz.rs` sends it any I2C transaction without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 5 entries under [Known discrepancies](#known-discrepancies).

## Datasheets

- [Datasheet (NXP)](https://www.nxp.com/docs/en/data-sheet/PCF85063A.pdf)
- [Product page (NXP)](https://www.nxp.com/products/PCF85063A)

## Reference drivers

- [linux rtc-pcf85063.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/rtc/rtc-pcf85063.c)
- [SensorLib SensorPCF85063.hpp](https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/time/pcf85063/SensorPCF85063.hpp)

## Devices using it (30 families, 37 variants)

[lilygo/t_display_s3_pro_mvsr_lora](../../../../../devices/lilygo/src/t_display_s3_pro_mvsr_lora), [waveshare/esp32_s3_audio_board](../../../../../devices/waveshare/src/esp32_s3_audio_board), [waveshare/esp32_s3_epaper_1_54](../../../../../devices/waveshare/src/esp32_s3_epaper_1_54), [waveshare/esp32_s3_epaper_3_97](../../../../../devices/waveshare/src/esp32_s3_epaper_3_97), [waveshare/esp32_s3_rgb_matrix](../../../../../devices/waveshare/src/esp32_s3_rgb_matrix), [waveshare/esp32_s3_rlcd_4_2](../../../../../devices/waveshare/src/esp32_s3_rlcd_4_2), [waveshare/esp32_s3_touch_amoled_1_75](../../../../../devices/waveshare/src/esp32_s3_touch_amoled_1_75), [waveshare/esp32_s3_touch_amoled_1_8](../../../../../devices/waveshare/src/esp32_s3_touch_amoled_1_8), [waveshare/esp32_s3_touch_amoled_2_06](../../../../../devices/waveshare/src/esp32_s3_touch_amoled_2_06), [waveshare/esp32_s3_touch_amoled_2_16](../../../../../devices/waveshare/src/esp32_s3_touch_amoled_2_16), [waveshare/esp32_s3_touch_lcd_1_46](../../../../../devices/waveshare/src/esp32_s3_touch_lcd_1_46), [waveshare/esp32_s3_touch_lcd_1_83](../../../../../devices/waveshare/src/esp32_s3_touch_lcd_1_83), [waveshare/esp32_s3_touch_lcd_1_85](../../../../../devices/waveshare/src/esp32_s3_touch_lcd_1_85), [waveshare/esp32_s3_touch_lcd_3_49](../../../../../devices/waveshare/src/esp32_s3_touch_lcd_3_49), [waveshare/esp32_s3_touch_lcd_3_5](../../../../../devices/waveshare/src/esp32_s3_touch_lcd_3_5), [waveshare/esp32_s3_touch_lcd_4_3c](../../../../../devices/waveshare/src/esp32_s3_touch_lcd_4_3c), [waveshare/esp32_s3_touch_lcd_4b](../../../../../devices/waveshare/src/esp32_s3_touch_lcd_4b), [waveshare/esp32_s3_touch_lcd_7c](../../../../../devices/waveshare/src/esp32_s3_touch_lcd_7c), [waveshare/esp32_c5_touch_lcd_1_69](../../../../../devices/waveshare/src/esp32_c5_touch_lcd_1_69), [waveshare/esp32_c5_touch_lcd_2_8](../../../../../devices/waveshare/src/esp32_c5_touch_lcd_2_8), [waveshare/esp32_c5_touch_lcd_3_5](../../../../../devices/waveshare/src/esp32_c5_touch_lcd_3_5), [waveshare/esp32_c6_epaper_1_54](../../../../../devices/waveshare/src/esp32_c6_epaper_1_54), [waveshare/esp32_c6_lcd_1_69](../../../../../devices/waveshare/src/esp32_c6_lcd_1_69), [waveshare/esp32_c6_touch_amoled_1_43](../../../../../devices/waveshare/src/esp32_c6_touch_amoled_1_43), [waveshare/esp32_c6_touch_amoled_1_8](../../../../../devices/waveshare/src/esp32_c6_touch_amoled_1_8), [waveshare/esp32_c6_touch_amoled_2_06](../../../../../devices/waveshare/src/esp32_c6_touch_amoled_2_06), and 4 more: see [the catalog](../../../../../docs/catalog.md).
