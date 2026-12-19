# LTR-553ALS

Lite-On environment / light sensor, I2C, I2C address 0x23.

Modelled in m5emu: [mod.rs](mod.rs) (ALS and PS), with the LTR-303ALS/LTR-329ALS as a variant.

## For the model

- Ambient light and proximity (CoreS3).
- I2C address 0x23 ([SensorLib SensorLTR553.hpp](https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/sensor/light_sensor/SensorLTR553.hpp#L38), [Mixly ltr553als.py](https://github.com/mixly/Mixly_Arduino/blob/af671a5c115076833956c56b04acbfd58424205c/boards/default/micropython/build/lib/ltr553als.py#L16)).
- ALS_CONTR 0x80, PS_CONTR 0x81, PS_LED 0x82, PS_N_PULSES 0x83, PS rate 0x84, ALS rate 0x85, PART_ID 0x86, MANUFAC_ID 0x87, ALS data 0x88, STATUS 0x8C ([SensorLib](https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/sensor/light_sensor/SensorLTR553.hpp#L567-L585), [Mixly](https://github.com/mixly/Mixly_Arduino/blob/af671a5c115076833956c56b04acbfd58424205c/boards/default/micropython/build/lib/ltr553als.py#L17-L25)).
- MANUFAC_ID reads 0x05 ([Mixly](https://github.com/mixly/Mixly_Arduino/blob/af671a5c115076833956c56b04acbfd58424205c/boards/default/micropython/build/lib/ltr553als.py#L47)). PART_ID value is (unverified); Linux knows the related LTR-559 as 0x9 in the high nibble ([ltr501.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/iio/light/ltr501.c#L1272-L1273)).

## Known discrepancies

- PART_ID reads 0x92 (guess).
- Counts: CH0 = lux × gain × integration / 100 ms, CH1 = CH0 × the infrared share, PS = proximity × 2047 (a model of the optics, guess).
- New-data bits clear when a channel's last data byte is read; a new ALS_MEAS_RATE restarts the integration (guess).
- INT, thresholds, persistence, PS offset and LED settings do not change what is reported.

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: 9 firmware proofs reached it (6 with console checks, 7 with a golden picture) on 3 devices, of 14 on devices that carry it ([coverage](../../../../../docs/coverage.json)): transfers of each proof's run that reached the model, recorded by `scripts/regress.py --coverage`.
- E3: 2 unit tests in this directory; whether their expected values come from the datasheet or from the model is not reviewed yet.
- E3 (robustness): `tests/fuzz.rs` sends it any I2C transaction without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 4 entries under [Known discrepancies](#known-discrepancies).

## Datasheets

- No official datasheet from the maker linked yet.

## Reference drivers

- [SensorLib: SensorLTR553.hpp](https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/sensor/light_sensor/SensorLTR553.hpp)
- [linux: light/ltr501.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/iio/light/ltr501.c)

## Devices using it (4 families, 4 variants)

[m5stack/cores3](../../../../../devices/m5stack/src/cores3), [m5stack/stackchan](../../../../../devices/m5stack/src/stackchan), [lilygo/t_display_s3_pro_mvsr_lora](../../../../../devices/lilygo/src/t_display_s3_pro_mvsr_lora), [mixgo/nova](../../../../../devices/mixgo/src/nova)
