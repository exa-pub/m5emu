# LTR-553ALS

Lite-On environment / light sensor, I2C, I2C address 0x23.

Modelled in m5emu: [mod.rs](mod.rs) (ALS and PS), with the LTR-303ALS/LTR-329ALS as a variant.

## For the model

- Ambient light and proximity.
- I2C address 0x23 ([SensorLib SensorLTR553.hpp](https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/sensor/light_sensor/SensorLTR553.hpp#L38), [Mixly ltr553als.py](https://github.com/mixly/Mixly_Arduino/blob/af671a5c115076833956c56b04acbfd58424205c/boards/default/micropython/build/lib/ltr553als.py#L16)).
- ALS_CONTR 0x80, PS_CONTR 0x81, PS_LED 0x82, PS_N_PULSES 0x83, PS rate 0x84, ALS rate 0x85, PART_ID
  0x86, MANUFAC_ID 0x87, ALS data 0x88, STATUS 0x8C ([SensorLib](https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/sensor/light_sensor/SensorLTR553.hpp#L567-L585), [Mixly](https://github.com/mixly/Mixly_Arduino/blob/af671a5c115076833956c56b04acbfd58424205c/boards/default/micropython/build/lib/ltr553als.py#L17-L25)).
- MANUFAC_ID reads 0x05 ([Mixly](https://github.com/mixly/Mixly_Arduino/blob/af671a5c115076833956c56b04acbfd58424205c/boards/default/micropython/build/lib/ltr553als.py#L47)). PART_ID value is (unverified); Linux knows the related LTR-559
  as 0x9 in the high nibble ([ltr501.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/iio/light/ltr501.c#L1272-L1273)).

## Known discrepancies

- PART_ID reads 0x92 (guess).
- PS = proximity × 2047 (guess).
- New-data bits clear when a channel's last data byte is read; a new ALS_MEAS_RATE restarts the
  integration (guess).
- INT, thresholds, persistence, PS offset and LED settings do not change what is reported.

## Correctness

[Evidence](../../../../../CONTRIBUTING.md#evidence-levels) counted by `scripts/catalog.py` (other bullets are kept):

- E4: 9 proofs reached it (8 with console checks, 7 with a golden picture) on 3 devices, of 15 on devices that carry it ([coverage](../../../../../docs/coverage.json)).
- E3: 2 unit tests here; not reviewed whether their expected values come from the datasheet or from the model.
- E3 (robustness): `tests/fuzz.rs` sends it any I2C transaction without a panic.
- E2: the facts under *For the model* cite pinned drivers or datasheets.
- E1: 4 entries under [Known discrepancies](#known-discrepancies).
- E5 ([driver oracle](../../../../../tests/driver-oracle/README.md), nightly): SensorLib reads the
  counts, which the drivers' lux formula turns back into the world's lux.

## Datasheets

- No datasheet from the maker is linked.

## Reference drivers

- [SensorLib: SensorLTR553.hpp](https://github.com/lewisxhe/SensorLib/blob/93d109d330a3b212b0a61236bbfcb1959df66f06/src/sensor/light_sensor/SensorLTR553.hpp)
- [linux: light/ltr501.c](https://github.com/torvalds/linux/blob/0c2bc7e77f8a46125d6da37a048612fe7dd4be24/drivers/iio/light/ltr501.c)
