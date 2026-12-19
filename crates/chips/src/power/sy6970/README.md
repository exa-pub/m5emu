# SY6970

Silergy switch-mode charger, I2C, I2C address 0x6A ([XPowersLib SY6970Constants.h](https://github.com/lewisxhe/XPowersLib/blob/17132a58605034281a47c4015f0d4fe08de5ac57/src/REG/SY6970Constants.h#L32), [ESPHome](https://github.com/esphome/esphome/blob/e7756d910d1228a6e7b5d4227cc49322ab385fee/esphome/components/sy6970/__init__.py#L73)).

Modelled in m5emu: [mod.rs](mod.rs), with the BQ25896 as a variant (charger, ADC, status, I2C watchdog, OTG).

## For the model

- BQ25896-like map (XPowersLib keeps both; the BQ25896 sits at 0x6B). Reg 0x14 bits 5:3 are the part number: 001 = SY6970, 000 = BQ25896 ([ESPHome sy6970.cpp](https://github.com/esphome/esphome/blob/e7756d910d1228a6e7b5d4227cc49322ab385fee/esphome/components/sy6970/sy6970.cpp#L14)).

## Known discrepancies

- Power-on register values (IINLIM 500 mA, ICHG 2048 mA, VREG 4208 mV, SYS_MIN 3.5 V, watchdog 40 s, charging on) are guesses.
- A conversion completes at once; USB input reads as an SDP port; pre-charge below 3.0 V; the NTC reads 25 °C as 50 % (guess).
- No faults, input-current optimiser, HVDCP or PumpExpress; the charge current is limited by IINLIM through a 90 % efficient buck (guess).

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: 8 firmware proofs reached it (3 with console checks, 6 with a golden picture) on 3 devices, of 8 on devices that carry it ([coverage](../../../../../docs/coverage.json)): transfers of each proof's run that reached the model, recorded by `scripts/regress.py --coverage`.
- E3: 2 unit tests in this directory; whether their expected values come from the datasheet or from the model is not reviewed yet.
- E3 (robustness): `tests/fuzz.rs` sends it any I2C transaction without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 3 entries under [Known discrepancies](#known-discrepancies).

## Datasheets

- No official datasheet from the maker linked yet.

## Reference drivers

- [XPowersLib PowersSY6970.tpp](https://github.com/lewisxhe/XPowersLib/blob/17132a58605034281a47c4015f0d4fe08de5ac57/src/PowersSY6970.tpp)
- [ESPHome sy6970.cpp](https://github.com/esphome/esphome/blob/e7756d910d1228a6e7b5d4227cc49322ab385fee/esphome/components/sy6970/sy6970.cpp)

## Devices using it (2 families, 2 variants)

[lilygo/t_cameraplus_s3](../../../../../devices/lilygo/src/t_cameraplus_s3), [lilygo/t_display_s3_pro_mvsr_lora](../../../../../devices/lilygo/src/t_display_s3_pro_mvsr_lora)
