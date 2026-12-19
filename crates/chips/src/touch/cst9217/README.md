# CST9217

Hynitron touch controller, I2C. Modelled by the [HYN-series model](../cst9220/mod.rs) with
`Variant::Cst9217` ([mod.rs](mod.rs)); known discrepancies in the [CST9220 README](../cst9220/README.md#known-discrepancies).

## For the model

- I2C 0x5A, 16-bit register addresses (report at 0xD000, mode commands 0xD1xx), chip ID 0x9217, 2 fingers ([SensorLib](https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/touch/TouchDrvCST92xx.hpp#L36)); the same driver covers the CST9220.
- xiaozhi uses the Waveshare `esp_lcd_touch_cst9217` component ([board](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/boards/waveshare/esp32-s3-touch-amoled-1.75/esp32-s3-touch-amoled-1.75.cc#L288)).
- m5emu: modelled as a variant of the CST9220 model.

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: 5 firmware proofs reached it (2 with console checks, 5 with a golden picture) on 2 devices, of 5 on devices that carry it ([coverage](../../../../../docs/coverage.json)): transfers of each proof's run that reached the model, recorded by `scripts/regress.py --coverage`.
- E3: 4 unit tests of the shared model ([cst9220](../cst9220)); none for this variant.
- E3 (robustness): `tests/fuzz.rs` sends the shared model ([cst9220](../cst9220)) any I2C transaction without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.

## Datasheets

- No official datasheet from the maker linked yet.

## Reference drivers

- [SensorLib: TouchDrvCST92xx.cpp](https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/touch/TouchDrvCST92xx.cpp)
- [LovyanGFX: Touch_CSTxxx.inl (Touch_CST9217)](https://github.com/lovyan03/LovyanGFX/blob/6b09d5c3bec906ad1b4b736ef5bb0060f097cdf9/src/lgfx/v1/touch/Touch_CSTxxx.inl#L280)

## Devices using it (2 families, 2 variants)

[waveshare/esp32_s3_touch_amoled_1_75](../../../../../devices/waveshare/src/esp32_s3_touch_amoled_1_75), [waveshare/esp32_c6_touch_amoled_2_16](../../../../../devices/waveshare/src/esp32_c6_touch_amoled_2_16) (option)
