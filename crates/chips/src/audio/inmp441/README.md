# INMP441

TDK InvenSense microphone, I2S.

Modelled in m5emu: [mod.rs](mod.rs).

## For the model

- I2S MEMS microphone: a model is an I2S RX source (24-bit samples left-justified in 32-bit slots, L/R pin selects the slot; per the datasheets, unverified against code).
- m5emu: modelled by the generic I2S microphone in [i2s_mic](../i2s_mic/mod.rs): the L/R pin picks the slot, `slot_word` makes the data word from a host sample, the capture path follows the enable.

## Known discrepancies

- The data word is taken as two's complement, MSB first, left-justified in the slot, 24 bits (18 on the SPH0645), with the other slot reading 0; the datasheets were not machine-readable here. Sensitivity is not modelled (a full-scale host sample is a full-scale word).

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: 13 firmware proofs reached it (12 with console checks, 12 with a golden picture) on 13 devices, of 29 on devices that carry it ([coverage](../../../../../docs/coverage.json)): transfers of each proof's run that reached the model, recorded by `scripts/regress.py --coverage`.
- E3: 1 unit test of the shared model ([i2s_mic](../i2s_mic)); none for this variant.
- E1: 1 entry under [Known discrepancies](#known-discrepancies).

## Datasheets

- [Datasheet (TDK)](https://invensense.tdk.com/wp-content/uploads/2015/02/INMP441.pdf)

## Devices using it (7 families, 10 variants)

[diy/bread_compact_esp32_s3](../../../../../devices/diy/src/bread_compact_esp32_s3), [lceda/eda_robot_pro](../../../../../devices/lceda/src/eda_robot_pro), [lceda/eda_tv_pro](../../../../../devices/lceda/src/eda_tv_pro), [minsi/k08_dual](../../../../../devices/minsi/src/k08_dual), [nologo/xingzhi_cube](../../../../../devices/nologo/src/xingzhi_cube), [lceda/eda_super_bear](../../../../../devices/lceda/src/eda_super_bear), [wdmomo/esp32_cgc](../../../../../devices/wdmomo/src/esp32_cgc)
