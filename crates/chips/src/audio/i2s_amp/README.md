# I2S amp (part not named)

maker unknown amplifier, I2S.

Modelled in m5emu: [mod.rs](mod.rs).

## For the model

- I2S input class-D amplifier with no control bus: a model is an I2S TX sink (m5emu plays the Core2 NS4168 this way). Boards here name no part.
- m5emu: modelled by the generic I2S amplifier in [i2s_amp](../i2s_amp/mod.rs): the enable pin switches the playback path, the strapped slot is its route.

## Known discrepancies

- The voltage thresholds by which the enable pin selects the slot are not modelled: the board names the slot when it puts the part on.
- The gain is taken as 0 dB (a full-scale sample is a full-scale output) and any word length is accepted.

## Correctness

Evidence by [level](../../../../../docs/audit/evidence.md#levels), counted by `scripts/catalog.py` (other bullets are kept):

- E4: 23 firmware proofs reached it (16 with console checks, 20 with a golden picture) on 20 devices, of 24 on devices that carry it ([coverage](../../../../../docs/coverage.json)): transfers of each proof's run that reached the model, recorded by `scripts/regress.py --coverage`.
- E3: 1 unit test in this directory; whether their expected values come from the datasheet or from the model is not reviewed yet.
- E1: 2 entries under [Known discrepancies](#known-discrepancies).

## Datasheets

- No official datasheet from the maker linked yet.

## Devices using it (17 families, 18 variants)

[diy/bread_compact_esp32_s3](../../../../../devices/diy/src/bread_compact_esp32_s3), [freenove/media_kit_1_14](../../../../../devices/freenove/src/media_kit_1_14), [guition/taiji_pi_s3](../../../../../devices/guition/src/taiji_pi_s3), [wk/esp32_s3_dev](../../../../../devices/wk/src/esp32_s3_dev), [zhengchen/tft_1_54](../../../../../devices/zhengchen/src/tft_1_54), [diy/bread_compact_esp32](../../../../../devices/diy/src/bread_compact_esp32), [diy/electronbot](../../../../../devices/diy/src/electronbot), [diy/otto_robot](../../../../../devices/diy/src/otto_robot), [doit/s3_aibox](../../../../../devices/doit/src/s3_aibox), [du/chatx](../../../../../devices/du/src/chatx), [generic/hu_087](../../../../../devices/generic/src/hu_087), [generic/minispeaker_0_96](../../../../../devices/generic/src/minispeaker_0_96), [kevin/sp_dev](../../../../../devices/kevin/src/sp_dev), [qebabe/xiaoche](../../../../../devices/qebabe/src/xiaoche), [wdmomo/esp32_cgc](../../../../../devices/wdmomo/src/esp32_cgc), [xiaozhi_vietnam/dtd](../../../../../devices/xiaozhi_vietnam/src/dtd), [xiaozhi_vietnam/nvt](../../../../../devices/xiaozhi_vietnam/src/nvt)
