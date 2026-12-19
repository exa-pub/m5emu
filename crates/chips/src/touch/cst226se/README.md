# CST226SE

Hynitron touch controller, I2C. Modelled by the [HYN-series model](../cst9220/mod.rs) with
`Variant::Cst226se` ([mod.rs](mod.rs)); known discrepancies in the [CST9220 README](../cst9220/README.md#known-discrepancies).

## For the model

- I2C 0x5A ([SensorLib](https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/touch/TouchDrvCST226.hpp#L36), [xiaozhi T-Display-S3 Pro](https://github.com/78/xiaozhi-esp32/blob/2aadcead61dca64a8b8d18e8831cb45d7593c2f6/main/boards/lilygo/t-display-s3-pro-mvsrlora/pin_config.h#L26)); chip type 0xA8, up to 5 fingers ([SensorLib](https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/touch/TouchDrvCST226.hpp#L86)).
- Register layout: read it from the SensorLib driver (not summarised here).
- m5emu: modelled as a variant of the CST9220 model.

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: 3 firmware proofs reached it (1 with console checks, 2 with a golden picture) on 1 device, of 3 on devices that carry it ([coverage](../../../../../docs/coverage.json)): transfers of each proof's run that reached the model, recorded by `scripts/regress.py --coverage`.
- E3: 4 unit tests of the shared model ([cst9220](../cst9220)); none for this variant.
- E3 (robustness): `tests/fuzz.rs` sends the shared model ([cst9220](../cst9220)) any I2C transaction without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.

## Datasheets

- No official datasheet from the maker linked yet.

## Reference drivers

- [SensorLib: TouchDrvCST226.cpp](https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/touch/TouchDrvCST226.cpp)

## Devices using it (1 families, 1 variants)

[lilygo/t_display_s3_pro_mvsr_lora](../../../../../devices/lilygo/src/t_display_s3_pro_mvsr_lora)
