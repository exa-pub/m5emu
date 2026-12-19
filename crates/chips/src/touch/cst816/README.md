# CST816

Hynitron touch controller, I2C. Modelled in [mod.rs](mod.rs): one model for the CST816S, CST816T,
CST816D, CST820 and CST716, told apart by the chip ID (`Variant`).

## For the model

- I2C 0x15 ([esp-bsp](https://github.com/espressif/esp-bsp/blob/850ee485e9b03c32bc2a2bbc433dbfe98c132a6d/components/lcd_touch/esp_lcd_touch_cst816s/include/esp_lcd_touch_cst816s.h#L39), [SensorLib](https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/touch/TouchDrvCST816.hpp#L36)).
- Gesture at 0x01 ([linux](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/input/touchscreen/hynitron-cst816x.c#L18); codes 0x01-0x04 slide, 0x0C long press), finger count at 0x02 ([esp-bsp](https://github.com/espressif/esp-bsp/blob/850ee485e9b03c32bc2a2bbc433dbfe98c132a6d/components/lcd_touch/esp_lcd_touch_cst816s/esp_lcd_touch_cst816s.c#L22)), X high/low at 0x03/0x04, Y at 0x05/0x06 ([SensorLib](https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/touch/TouchDrvCST816.hpp#L103)). Single touch.
- Chip ID at 0xA7: 0xB4 CST816S, 0xB5 CST816T, 0xB6 CST816D, 0xB7 CST820, 0x20 CST716 ([SensorLib](https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/touch/TouchDrvCST816.hpp#L111)); firmware version at 0xA9; 0xFE disables auto-sleep, 0xE5 sleeps.
- Auto-sleep is real: SensorLib notes some CST816T return all 0xFF after auto-sleep is turned off ([SensorLib](https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/touch/TouchDrvCST816.cpp#L45)). Asleep it can stop acknowledging its address: xiaozhi resets a CST820B before probing for that reason ([xiaozhi](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/boards/waveshare/amoled_2_06_touch.h#L18)); that a touch wakes it is unverified.
- m5emu: modelled — report, identity, gestures (swipes, click, double click, long press), INT pulses per IrqCtl, reset and deep sleep.

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: 42 firmware proofs reached it (21 with console checks, 40 with a golden picture) on 27 devices, of 67 on devices that carry it ([coverage](../../../../../docs/coverage.json)): transfers of each proof's run that reached the model, recorded by `scripts/regress.py --coverage`.
- E3: 7 unit tests in this directory; whether their expected values come from the datasheet or from the model is not reviewed yet.
- E3 (robustness): `tests/fuzz.rs` sends it any I2C transaction without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 6 entries under [Known discrepancies](#known-discrepancies).

## Datasheets

- [CST816S register declaration (Waveshare copy)](https://www.waveshare.com/w/upload/c/c2/CST816S_register_declaration.pdf), linked by LovyanGFX ([Touch_CSTxxx.inl](https://github.com/lovyan03/LovyanGFX/blob/6b09d5c3bec906ad1b4b736ef5bb0060f097cdf9/src/lgfx/v1/touch/Touch_CSTxxx.inl#L23))
- [CST816S datasheet (Waveshare copy)](https://files.waveshare.com/upload/5/51/CST816S_Datasheet_EN.pdf)
- [CST816S datasheet v1.3 (BuyDisplay copy)](https://www.buydisplay.com/download/ic/DS-CST816S_DS_V1.3.pdf)
- No official datasheet from the maker linked yet (the copies above are mirrors).

## Known discrepancies

Guesses of the model, where the documents say nothing:

- IrqCtl (0xFA) resets to 0x60 (periodic pulses while touched, a pulse on every change); a pulse
  is IrqPluseWidth long and comes every NorScanPer while touched.
- 0x00, 0xA8 (project), the BPC registers read 0; 0xA9 (firmware version) reads 0x01.
- Gestures: a lift after more than 30 px is a swipe, otherwise a click; double click (with
  MotionMask bit 0) within 400 ms; long press after 1 s still. The gesture register keeps its
  code until the next press. Continuous swipes (MotionMask bits 1-2) are not modelled.
- After a lift the coordinates keep the last position; bits 7:6 of 0x03 read 0.
- Sleep is a write of 0x03 to 0xE5 (SensorLib) or 0xA5 (LovyanGFX); both are accepted. In deep
  sleep the chip does not acknowledge its address until reset.
- Standby after AutoSleepTime is not modelled: the chip keeps answering, and the CST816T's
  all-0xFF reads after auto-sleep is turned off are not reproduced.

## Reference drivers

- [esp-bsp: esp_lcd_touch_cst816s](https://github.com/espressif/esp-bsp/tree/850ee485e9b03c32bc2a2bbc433dbfe98c132a6d/components/lcd_touch/esp_lcd_touch_cst816s)
- [SensorLib: TouchDrvCST816.cpp](https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/touch/TouchDrvCST816.cpp)
- [linux: hynitron-cst816x.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/input/touchscreen/hynitron-cst816x.c)

## Devices using it (19 families, 23 variants)

[espressif/esp_vocat](../../../../../devices/espressif/src/esp_vocat), [espressif/esp_sensairshuttle](../../../../../devices/espressif/src/esp_sensairshuttle), [assistant_core/box_2_0_touch](../../../../../devices/assistant_core/src/box_2_0_touch), [cyberai/vocat](../../../../../devices/cyberai/src/vocat), [guition/taiji_pi_s3](../../../../../devices/guition/src/taiji_pi_s3), [kevin/sp_dev](../../../../../devices/kevin/src/sp_dev), [lilygo/t_cameraplus_s3](../../../../../devices/lilygo/src/t_cameraplus_s3), [lilygo/t_circle_s3](../../../../../devices/lilygo/src/t_circle_s3), [nologo/xingzhi_metal_1_54](../../../../../devices/nologo/src/xingzhi_metal_1_54), [spotpear/ball](../../../../../devices/spotpear/src/ball), [spotpear/esp32_s3_ai_driver_board](../../../../../devices/spotpear/src/esp32_s3_ai_driver_board), [waveshare/esp32_s3_touch_lcd_1_54](../../../../../devices/waveshare/src/esp32_s3_touch_lcd_1_54), [waveshare/esp32_s3_touch_lcd_1_83](../../../../../devices/waveshare/src/esp32_s3_touch_lcd_1_83), [waveshare/esp32_s3_touch_lcd_1_85](../../../../../devices/waveshare/src/esp32_s3_touch_lcd_1_85), [guition/jc3636k718c](../../../../../devices/guition/src/jc3636k718c), [waveshare/esp32_c5_touch_lcd_1_69](../../../../../devices/waveshare/src/esp32_c5_touch_lcd_1_69), [waveshare/esp32_c6_touch_amoled_1_8](../../../../../devices/waveshare/src/esp32_c6_touch_amoled_1_8) (option), [waveshare/esp32_c6_touch_lcd_1_54](../../../../../devices/waveshare/src/esp32_c6_touch_lcd_1_54), [waveshare/esp32_c6_touch_lcd_1_83](../../../../../devices/waveshare/src/esp32_c6_touch_lcd_1_83)
