# MSM261S4030H0R

MEMSensing microphone, I2S.

Modelled in m5emu: [mod.rs](mod.rs).

## For the model

- I2S MEMS microphone: a model is an I2S RX source (24-bit samples left-justified in 32-bit slots, L/R pin selects the slot; per the datasheets, unverified against code).
- m5emu: modelled by the generic I2S microphone in [i2s_mic](../i2s_mic/mod.rs): the L/R pin picks the slot, `slot_word` makes the data word from a host sample, the capture path follows the enable.

## Known discrepancies

- The data word is taken as two's complement, MSB first, left-justified in the slot, 24 bits (18 on the SPH0645), with the other slot reading 0; the datasheets were not machine-readable here. Sensitivity is not modelled (a full-scale host sample is a full-scale word).

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: 6 firmware proofs reached it (2 with console checks, 6 with a golden picture) on 4 devices, of 9 on devices that carry it ([coverage](../../../../../docs/coverage.json)): transfers of each proof's run that reached the model, recorded by `scripts/regress.py --coverage`.
- E3: 1 unit test of the shared model ([i2s_mic](../i2s_mic)); none for this variant.
- E1: 1 entry under [Known discrepancies](#known-discrepancies).

## Datasheets

- No official datasheet from the maker linked yet.

## Devices using it (6 families, 6 variants)

[espressif/esp32_s3_eye](../../../../../devices/espressif/src/esp32_s3_eye), [lilygo/t_cameraplus_s3](../../../../../devices/lilygo/src/t_cameraplus_s3), [lilygo/t_circle_s3](../../../../../devices/lilygo/src/t_circle_s3), [waveshare/esp32_s3_touch_lcd_1_46](../../../../../devices/waveshare/src/esp32_s3_touch_lcd_1_46), [waveshare/esp32_s3_touch_lcd_1_85](../../../../../devices/waveshare/src/esp32_s3_touch_lcd_1_85), [lilygo/t_display_s3_pro_mvsr_lora](../../../../../devices/lilygo/src/t_display_s3_pro_mvsr_lora) (option)
